//! Moving raw HID reports to and from a device.
//!
//! [`HidTransport`] holds every handle a protocol needs for one device. On Windows a single USB
//! interface shows up as one handle per HID collection (for Logitech, one for short reports and
//! one for long reports), so writes go to the handle for that report and reads watch them all.

use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
pub use native::{open_path, HidTransport, LINUX_PERMISSION};
#[cfg(target_arch = "wasm32")]
pub use web::HidTransport;

/// The longest input report any driver reads, with its report ID (Wooting's largest).
pub const READ_MAX: usize = 2048;

pub trait Transport: Send {
    /// Sends one report. The first byte is the report ID.
    fn write(&self, report: &[u8]) -> io::Result<()>;
    /// Waits up to `timeout` for one report from any handle. `Ok(None)` means nothing arrived.
    fn read(&self, timeout: Duration) -> io::Result<Option<Vec<u8>>>;
    /// Sends a feature report (SET_REPORT). The first byte is the report ID.
    fn send_feature(&self, _report: &[u8]) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
    /// Asks for feature report `id` (GET_REPORT): `len` bytes, without the report ID.
    fn get_feature(&self, _id: u8, _len: usize) -> io::Result<Vec<u8>> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
    /// Asks for input report `id` (GET_REPORT): `len` bytes, without the report ID. Browsers
    /// can't.
    fn get_input(&self, _id: u8, _len: usize) -> io::Result<Vec<u8>> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::io;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::{Transport, READ_MAX};
    use crate::device::PhysicalDevice;

    /// One hidapi context for the whole process. Creating one lists every HID device (about
    /// 100 ms on Windows), and opening a device by its path doesn't need that list.
    static API: std::sync::OnceLock<Mutex<hidapi::HidApi>> = std::sync::OnceLock::new();

    /// Opens a HID device by its OS path, through the shared context.
    pub fn open_path(path: &std::ffi::CStr) -> io::Result<hidapi::HidDevice> {
        let api = match API.get() {
            Some(api) => api,
            None => {
                let created = hidapi::HidApi::new().map_err(io::Error::other)?;
                API.get_or_init(|| Mutex::new(created))
            }
        };
        let api = api.lock().unwrap_or_else(|e| e.into_inner());
        api.open_path(path).map_err(|e| {
            let text = e.to_string();
            if cfg!(target_os = "linux") && text.contains("Permission denied") {
                io::Error::new(io::ErrorKind::PermissionDenied, LINUX_PERMISSION)
            } else {
                io::Error::other(text)
            }
        })
    }

    /// Linux lets only root open a device unless a rule allows it. The .deb and .rpm install
    /// AnyGear's rules; the AppImage can't, so say how.
    pub const LINUX_PERMISSION: &str = "Linux doesn't let AnyGear open this device yet. Install AnyGear's .deb or .rpm package, which adds the permission, or follow the steps at anygear.app/download#linux, then unplug the device and plug it back in.";

    /// Real device access through `hidapi`, for a chosen set of a device's interfaces.
    pub struct HidTransport {
        /// (report ID this handle is written with, or None for "any", handle)
        handles: Vec<(Option<u8>, hidapi::HidDevice)>,
    }

    impl HidTransport {
        /// Opens the interfaces of `device` whose `(usage_page, usage)` is listed, tagged with the
        /// report ID that should be written to each. Paths opened twice are only opened once.
        pub fn open(
            device: &PhysicalDevice,
            wanted: &[(u16, u16, Option<u8>)],
        ) -> io::Result<Self> {
            let mut handles = Vec::new();
            let mut opened_paths: Vec<&str> = Vec::new();
            for (page, usage, report_id) in wanted {
                let Some(interface) = device
                    .interfaces
                    .iter()
                    .find(|i| i.usage_page == *page && i.usage == *usage)
                else {
                    continue;
                };
                if opened_paths.contains(&interface.path.as_str()) {
                    // One OS handle carries several collections (Linux, macOS). Writes with any
                    // report ID fall back to the first handle, so there's nothing more to open.
                    continue;
                }
                let path =
                    std::ffi::CString::new(interface.path.clone()).map_err(io::Error::other)?;
                let handle = open_path(&path)?;
                opened_paths.push(&interface.path);
                handles.push((*report_id, handle));
            }
            if handles.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "no matching interface",
                ));
            }
            Ok(Self { handles })
        }

        /// Opens one interface (one collection, on Windows) by itself.
        pub fn open_one(interface: &crate::device::DeviceInterface) -> io::Result<Self> {
            let path = std::ffi::CString::new(interface.path.clone()).map_err(io::Error::other)?;
            Ok(Self {
                handles: vec![(None, open_path(&path)?)],
            })
        }

        fn first(&self) -> io::Result<&hidapi::HidDevice> {
            self.handles
                .first()
                .map(|(_, h)| h)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no handle"))
        }
    }

    impl Transport for HidTransport {
        fn write(&self, report: &[u8]) -> io::Result<()> {
            let id = report.first().copied();
            let handle = self
                .handles
                .iter()
                .find(|(rid, _)| *rid == id)
                .or_else(|| self.handles.first())
                .map(|(_, h)| h)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no handle"))?;
            handle.write(report).map(drop).map_err(io::Error::other)
        }

        fn send_feature(&self, report: &[u8]) -> io::Result<()> {
            self.first()?
                .send_feature_report(report)
                .map_err(io::Error::other)
        }

        fn get_feature(&self, id: u8, len: usize) -> io::Result<Vec<u8>> {
            let mut buf = vec![0u8; len + 1];
            buf[0] = id;
            let n = self
                .first()?
                .get_feature_report(&mut buf)
                .map_err(io::Error::other)?;
            // hidapi counts the report ID in what it returns.
            Ok(buf[1..n.clamp(1, len + 1)].to_vec())
        }

        fn get_input(&self, id: u8, len: usize) -> io::Result<Vec<u8>> {
            let mut buf = vec![0u8; len + 1];
            buf[0] = id;
            let n = self
                .first()?
                .get_input_report(&mut buf)
                .map_err(io::Error::other)?;
            Ok(buf[1..n.clamp(1, len + 1)].to_vec())
        }

        fn read(&self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
            let deadline = Instant::now() + timeout;
            let slice = (10 / self.handles.len().max(1)).max(1) as i32;
            // Wooting keyboards answer with reports up to 2,047 bytes; everything else fits in 64.
            let mut buf = [0u8; READ_MAX];
            loop {
                for (_, handle) in &self.handles {
                    let n = handle
                        .read_timeout(&mut buf, slice)
                        .map_err(io::Error::other)?;
                    if n > 0 {
                        return Ok(Some(buf[..n].to_vec()));
                    }
                }
                if Instant::now() >= deadline {
                    return Ok(None);
                }
            }
        }
    }
}

/// Device access in the browser: the same interface, through the page's WebHID (see `web`).
#[cfg(target_arch = "wasm32")]
mod web {
    use std::io;
    use std::time::Duration;

    use super::{Transport, READ_MAX};
    use crate::device::PhysicalDevice;

    pub struct HidTransport {
        /// (report ID this handle is written with, or None for "any", the page's handle)
        handles: Vec<(Option<u8>, i32)>,
    }

    impl HidTransport {
        /// Opens the interfaces of `device` whose `(usage_page, usage)` is listed, as the
        /// computer version does.
        pub fn open(
            device: &PhysicalDevice,
            wanted: &[(u16, u16, Option<u8>)],
        ) -> io::Result<Self> {
            let mut transport = Self {
                handles: Vec::new(),
            };
            let mut opened_paths: Vec<&str> = Vec::new();
            for (page, usage, report_id) in wanted {
                let Some(interface) = device
                    .interfaces
                    .iter()
                    .find(|i| i.usage_page == *page && i.usage == *usage)
                else {
                    continue;
                };
                if opened_paths.contains(&interface.path.as_str()) {
                    continue;
                }
                let path = interface.path.as_bytes();
                // SAFETY: the buffer is valid for its length for the duration of the call.
                let handle = unsafe { crate::web::hid_open(path.as_ptr(), path.len()) };
                if handle <= 0 {
                    // Dropping `transport` closes what was opened so far.
                    return Err(crate::web::error());
                }
                opened_paths.push(&interface.path);
                transport.handles.push((*report_id, handle));
            }
            if transport.handles.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "no matching interface",
                ));
            }
            Ok(transport)
        }

        /// Opens one interface (one collection) by itself.
        pub fn open_one(interface: &crate::device::DeviceInterface) -> io::Result<Self> {
            let path = interface.path.as_bytes();
            // SAFETY: the buffer is valid for its length for the duration of the call.
            let handle = unsafe { crate::web::hid_open(path.as_ptr(), path.len()) };
            if handle <= 0 {
                return Err(crate::web::error());
            }
            Ok(Self {
                handles: vec![(None, handle)],
            })
        }

        fn first(&self) -> io::Result<i32> {
            self.handles
                .first()
                .map(|(_, h)| *h)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no handle"))
        }
    }

    impl Drop for HidTransport {
        fn drop(&mut self) {
            for (_, handle) in &self.handles {
                // SAFETY: a plain call into the page.
                unsafe { crate::web::hid_close(*handle) };
            }
        }
    }

    impl Transport for HidTransport {
        fn write(&self, report: &[u8]) -> io::Result<()> {
            let id = report.first().copied();
            let handle = self
                .handles
                .iter()
                .find(|(rid, _)| *rid == id)
                .or_else(|| self.handles.first())
                .map(|(_, h)| *h)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no handle"))?;
            // SAFETY: the buffer is valid for its length for the duration of the call.
            match unsafe { crate::web::hid_write(handle, report.as_ptr(), report.len()) } {
                0 => Ok(()),
                _ => Err(crate::web::error()),
            }
        }

        fn read(&self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
            let handles: Vec<i32> = self.handles.iter().map(|(_, h)| *h).collect();
            let mut buf = [0u8; READ_MAX];
            // SAFETY: both buffers are valid for their lengths for the duration of the call.
            let n = unsafe {
                crate::web::hid_read(
                    handles.as_ptr(),
                    handles.len(),
                    buf.as_mut_ptr(),
                    buf.len(),
                    timeout.as_secs_f64() * 1000.0,
                )
            };
            match n {
                0 => Ok(None),
                n if n > 0 => Ok(Some(buf[..(n as usize).min(buf.len())].to_vec())),
                _ => Err(crate::web::error()),
            }
        }

        fn send_feature(&self, report: &[u8]) -> io::Result<()> {
            let handle = self.first()?;
            // SAFETY: the buffer is valid for its length for the duration of the call.
            match unsafe { crate::web::hid_send_feature(handle, report.as_ptr(), report.len()) } {
                0 => Ok(()),
                _ => Err(crate::web::error()),
            }
        }

        fn get_feature(&self, id: u8, len: usize) -> io::Result<Vec<u8>> {
            let handle = self.first()?;
            let mut buf = vec![0u8; len];
            // SAFETY: the buffer is valid for its length for the duration of the call.
            let n = unsafe { crate::web::hid_get_feature(handle, id, buf.as_mut_ptr(), buf.len()) };
            match n {
                n if n >= 0 => {
                    buf.truncate(n as usize);
                    Ok(buf)
                }
                _ => Err(crate::web::error()),
            }
        }
    }
}

/// One scripted exchange: the exact request expected, and the reports sent back for it.
pub type Exchange = (Vec<u8>, Vec<Vec<u8>>);

/// A scripted device for tests: each expected request is answered with the given replies.
pub struct MockTransport {
    script: Mutex<VecDeque<Exchange>>,
    pending: Mutex<VecDeque<Vec<u8>>>,
    pub writes: Mutex<Vec<Vec<u8>>>,
}

impl MockTransport {
    /// `script`: in order, the exact request expected and the reports to send back for it.
    pub fn new(script: Vec<Exchange>) -> Self {
        Self {
            script: Mutex::new(script.into()),
            pending: Mutex::new(VecDeque::new()),
            writes: Mutex::new(Vec::new()),
        }
    }

    /// True once every scripted request has been made.
    pub fn finished(&self) -> bool {
        self.script.lock().unwrap().is_empty()
    }
}

impl Transport for MockTransport {
    fn write(&self, report: &[u8]) -> io::Result<()> {
        self.writes.lock().unwrap().push(report.to_vec());
        let (expected, replies) = self
            .script
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| io::Error::other(format!("unexpected write {report:02x?}")))?;
        if expected != report {
            return Err(io::Error::other(format!(
                "expected write {expected:02x?}, got {report:02x?}"
            )));
        }
        self.pending.lock().unwrap().extend(replies);
        Ok(())
    }

    fn read(&self, _timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        Ok(self.pending.lock().unwrap().pop_front())
    }

    /// Scripted like a write.
    fn send_feature(&self, report: &[u8]) -> io::Result<()> {
        self.write(report)
    }

    /// The next scripted reply, or nothing.
    fn get_feature(&self, _id: u8, _len: usize) -> io::Result<Vec<u8>> {
        Ok(self.pending.lock().unwrap().pop_front().unwrap_or_default())
    }

    /// The next scripted reply, or nothing.
    fn get_input(&self, _id: u8, _len: usize) -> io::Result<Vec<u8>> {
        Ok(self.pending.lock().unwrap().pop_front().unwrap_or_default())
    }
}

/// Wraps a transport and remembers every report sent and received, in order. Used to record
/// real devices so tests can replay exactly what the hardware sends.
pub struct RecordingTransport<T: Transport> {
    inner: T,
    pub log: Mutex<Vec<(bool, Vec<u8>)>>,
}

impl<T: Transport> RecordingTransport<T> {
    pub fn new(inner: T) -> Self {
        Self {
            inner,
            log: Mutex::new(Vec::new()),
        }
    }

    /// The recording as scripted exchanges: each write with the reports that followed it.
    pub fn exchanges(&self) -> Vec<Exchange> {
        let mut out: Vec<Exchange> = Vec::new();
        for (sent, report) in self.log.lock().unwrap().iter() {
            if *sent {
                out.push((report.clone(), Vec::new()));
            } else if let Some(last) = out.last_mut() {
                last.1.push(report.clone());
            }
        }
        out
    }
}

impl<T: Transport> Transport for RecordingTransport<T> {
    fn write(&self, report: &[u8]) -> io::Result<()> {
        self.log.lock().unwrap().push((true, report.to_vec()));
        self.inner.write(report)
    }

    fn read(&self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        let report = self.inner.read(timeout)?;
        if let Some(r) = &report {
            self.log.lock().unwrap().push((false, r.clone()));
        }
        Ok(report)
    }

    fn send_feature(&self, report: &[u8]) -> io::Result<()> {
        self.log.lock().unwrap().push((true, report.to_vec()));
        self.inner.send_feature(report)
    }

    fn get_feature(&self, id: u8, len: usize) -> io::Result<Vec<u8>> {
        let report = self.inner.get_feature(id, len)?;
        self.log.lock().unwrap().push((false, report.clone()));
        Ok(report)
    }

    fn get_input(&self, id: u8, len: usize) -> io::Result<Vec<u8>> {
        let report = self.inner.get_input(id, len)?;
        self.log.lock().unwrap().push((false, report.clone()));
        Ok(report)
    }
}
