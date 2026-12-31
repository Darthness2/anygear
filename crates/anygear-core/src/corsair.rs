//! Corsair's newer mice and keyboards, on the protocol ckb-next calls Bragi: the Ironclaw RGB
//! Wireless (by cable, or through its own or a Slipstream receiver) and the Vanguard 96 family.
//!
//! One report each way, without a report ID, on a vendor collection (usage page 0xFF42, usage 1,
//! on the mouse's second interface):
//!
//! - Mouse, 64 bytes: `[08 | slot, command, arguments...]`, answered by
//!   `[slot, command, status, value...]`. Slot 0 is what the cable goes to, the mouse or the
//!   receiver; a receiver passes slots 1 to 7 on to what is paired to it.
//! - Vanguard, 1024 bytes on the third interface: `[00, 01, 00, command, arguments...]`, answered
//!   with the command at byte 3, the status at 4 and the value from 5.
//!
//! Commands: `01` sets a property (`property, 00, value, value`), `02` gets one, `0D` opens a
//! file on a handle, `09` asks how long it is, `08` reads on, `06` and `07` write, `05` closes.
//!
//! Property 3 is the mode: 1, the device follows what it has saved, or 2, a program drives it.
//! In mode 1 the Ironclaw refuses changes, so AnyGear switches to 2, makes the change and goes
//! straight back to 1, where the polling rate and brightness stay as set. It never leaves a device
//! in mode 2: that needs a program to keep driving it, and stops the Vanguard's dial. A device
//! already in mode 2 belongs to iCUE and is left alone.
//!
//! The mouse's DPI steps are in its saved profile: file 0007 is the profile's header (magic F11E,
//! a revision at 2, the settings table's file number at 8) and the settings table (magic D43D, a
//! count, then six bytes each: a number and its value) has the steps' X and Y from 0x23 and which
//! are on in 0x1F. As iCUE does, a change writes the table, then the header with its revision
//! raised. Only bytes of the steps change; both files are read back, and put back if that fails.
//!
//! Sources, facts only: ckb-next (GPL-2.0), OpenLinkHub (GPL-3.0), hex-dump/perihub (MIT) and
//! OpenMouse-Project/mouse-protocol (AGPL-3.0), which has recordings of iCUE and tried the cable
//! part on a real Ironclaw. Changes through a receiver, and everything on the Vanguard, haven't
//! been tried by anyone we know of in the form AnyGear sends them. The files for pairing
//! (0005 and 0006) are never opened.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::sync::Mutex;
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue, LightZone};
use crate::clock::Instant;
use crate::device::DeviceInterface;
use crate::transport::Transport;

pub const VENDOR: u16 = 0x1b1c;
const PAGE: u16 = 0xff42;

/// The Ironclaw RGB Wireless's own receiver: nothing else ships with it.
const IRONCLAW_RECEIVER: u16 = 0x1b66;
const IRONCLAW: u16 = 0x1b4c;
/// Corsair receivers that pass requests on, by USB product ID. Only these are asked what is
/// paired to them.
pub const RECEIVERS: [u16; 4] = [IRONCLAW_RECEIVER, 0x1bdc, 0x1ba6, 0x2b00];

pub fn is_receiver(product_id: u16) -> bool {
    RECEIVERS.contains(&product_id)
}

const SET: u8 = 0x01;
const GET: u8 = 0x02;
const CLOSE: u8 = 0x05;
const WRITE: u8 = 0x06;
const WRITE_ON: u8 = 0x07;
const READ: u8 = 0x08;
const LENGTH: u8 = 0x09;
const OPEN: u8 = 0x0d;

const RATE: u8 = 0x01;
const BRIGHTNESS: u8 = 0x02;
const MODE: u8 = 0x03;
const BATTERY: u8 = 0x0f;
const BATTERY_STATUS: u8 = 0x10;
const PRODUCT: u8 = 0x12;
const DPI_X: u8 = 0x21;
const PAIRED: u8 = 0x36;
const STEP_IN_USE: u8 = 0x4f;

const HARDWARE: u16 = 1;
const SOFTWARE: u16 = 2;

const HEADER_FILE: u16 = 0x0007;
const HEADER_MAGIC: u16 = 0xf11e;
const TABLE_MAGIC: u16 = 0xd43d;
const STEPS_ON: u16 = 0x1f;
const STEP_X: u16 = 0x23;
/// Steps are numbered from 0x23 in pairs, up to the "sniper" step at 0x2D.
const MAX_STEPS: u16 = 5;
/// Far more than either file; a longer one isn't what AnyGear thinks it is.
const FILE_MAX: usize = 1024;

const REPLY: Duration = Duration::from_millis(500);
/// How long values that take a trip through mode 2 to read are kept, so an open page doesn't
/// switch the mode every few seconds.
const KEEP: Duration = Duration::from_secs(600);

/// Polling rates by their number: 1 is 125 Hz.
const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
const MOUSE_RATES: usize = 4;

pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 18000;
const DPI_STEP: u16 = 50;

pub const MOUSE_ZONE: &str = "combined";
pub const KEYBOARD_ZONE: &str = "backlight";

pub const IN_USE_NOTICE: &str = "Another program is driving this device, most likely Corsair iCUE. Close it to change settings here. If none is running, unplug the device or switch it off and on.";

#[derive(Debug)]
pub enum CorsairError {
    Io(io::Error),
    NoReply,
    Refused(u8),
    /// Another program (iCUE) is driving it.
    InUse,
    Garbled,
    /// The change didn't land and the old settings are back.
    NotKept,
    /// The change didn't land and neither did the old settings.
    Lost,
    /// Saved, but the mouse is on another of its own profiles.
    OtherProfile,
    /// Only possible by cable.
    NeedsCable,
    Invalid,
}

impl fmt::Display for CorsairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CorsairError::Io(e) => write!(f, "couldn't talk to the device: {e}"),
            CorsairError::NoReply => write!(f, "the device didn't answer; if it's wireless, move it to wake it"),
            CorsairError::Refused(status) => write!(f, "the device refused (code {status})"),
            CorsairError::InUse => write!(f, "{}", IN_USE_NOTICE.trim_end_matches('.')),
            CorsairError::Garbled => write!(f, "the device's answer didn't make sense, so nothing was changed"),
            CorsairError::NotKept => write!(f, "the device didn't keep the change, so its settings are as they were"),
            CorsairError::Lost => write!(f, "the device didn't keep the change and may have lost some settings; check them on this page"),
            CorsairError::OtherProfile => write!(f, "the DPI was saved to the mouse's first profile, but it is using another one now; switch with its profile button"),
            CorsairError::NeedsCable => write!(f, "to change the polling rate, plug the mouse in with its cable"),
            CorsairError::Invalid => write!(f, "that isn't a setting this device offers"),
        }
    }
}

impl From<io::Error> for CorsairError {
    fn from(e: io::Error) -> Self {
        CorsairError::Io(e)
    }
}

/// Which of the two shapes a device's reports have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Mouse,
    Vanguard,
}

impl Shape {
    /// The report's length, and where the command goes in a request and comes in a reply.
    fn layout(self) -> (usize, usize) {
        match self {
            Shape::Mouse => (64, 1),
            Shape::Vanguard => (1024, 3),
        }
    }
}

/// A device across calls: its USB product ID and slot.
type Key = (u16, u8);

/// Devices AnyGear switched to mode 2 and hasn't seen back in mode 1 yet, so a mouse that
/// dropped off in between (changing the polling rate restarts it) isn't taken for iCUE's.
static OWED: Mutex<Vec<Key>> = Mutex::new(Vec::new());
/// Values that could only be read in mode 2: when, and what (`None`: not even then).
type Kept<V> = Mutex<BTreeMap<V, (Instant, Option<Vec<u16>>)>>;
static KEPT: Kept<(Key, u8)> = Mutex::new(BTreeMap::new());
/// What was last seen paired to each receiver: slot and product ID.
static SEEN: Mutex<BTreeMap<u16, (u8, u16)>> = Mutex::new(BTreeMap::new());

/// The key DPI steps are kept under; not a property.
const STEPS: u8 = 0xff;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Corsair<T: Transport> {
    transport: T,
    shape: Shape,
    key: Key,
    /// An earlier request went unanswered, so its reply may still come.
    late: Cell<bool>,
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

/// The collections that may take requests, likeliest first, each path once.
fn candidates(interfaces: &[DeviceInterface], shape: Shape) -> Vec<&DeviceInterface> {
    let number = match shape {
        Shape::Mouse => 1,
        Shape::Vanguard => 2,
    };
    let mut out: Vec<_> = interfaces
        .iter()
        .filter(|i| i.usage_page >= 0xff00)
        .collect();
    out.sort_by_key(|i| {
        (
            i.interface_number != number,
            i.usage_page != PAGE,
            i.usage != 1,
        )
    });
    let mut seen: Vec<&str> = Vec::new();
    out.retain(|i| {
        let fresh = !seen.contains(&i.path.as_str());
        seen.push(&i.path);
        fresh
    });
    out
}

/// Opens the collection that answers. Only asks for the mode, which changes nothing.
pub fn find<T, F>(
    interfaces: &[DeviceInterface],
    shape: Shape,
    product_id: u16,
    mut open: F,
) -> Result<Corsair<T>, CorsairError>
where
    T: Transport,
    F: FnMut(&DeviceInterface) -> io::Result<T>,
{
    let mut last = CorsairError::Io(io::Error::new(
        io::ErrorKind::NotFound,
        "its settings connection wasn't found; unplug it and plug it back in",
    ));
    for interface in candidates(interfaces, shape) {
        let device = match open(interface) {
            Ok(t) => Corsair::new(t, shape, product_id),
            Err(e) => {
                last = e.into();
                continue;
            }
        };
        match device.get(MODE) {
            Ok(_) | Err(CorsairError::Refused(_)) => return Ok(device),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// What a receiver has paired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paired {
    /// This product ID in this slot. It may be asleep.
    Device { slot: u8, product_id: u16 },
    /// Nothing answered: asleep, off or not paired.
    Silent,
}

impl<T: Transport> Corsair<T> {
    pub fn new(transport: T, shape: Shape, product_id: u16) -> Self {
        Self {
            transport,
            shape,
            key: (product_id, 0),
            late: Cell::new(false),
        }
    }

    /// Talks to what is paired in `slot` of a receiver from now on.
    pub fn through(mut self, slot: u8) -> Self {
        self.key.1 = slot & 7;
        self
    }

    fn wireless(&self) -> bool {
        self.key.1 != 0
    }

    /// Sends one request to a slot and returns the reply's value.
    fn ask(&self, slot: u8, request: &[u8]) -> Result<Vec<u8>, CorsairError> {
        let (length, at) = self.shape.layout();
        let mut report = vec![0u8; length + 1];
        match self.shape {
            Shape::Mouse => report[1] = 0x08 | slot,
            Shape::Vanguard => report[2] = 0x01,
        }
        report[1 + at..1 + at + request.len()].copy_from_slice(request);
        if self.late.replace(false) {
            while self.transport.read(Duration::ZERO)?.is_some() {}
        }
        self.transport.write(&report)?;
        let started = Instant::now();
        loop {
            let left = REPLY.saturating_sub(started.elapsed());
            let Some(reply) = self.transport.read(left)? else {
                self.late.set(true);
                return Err(CorsairError::NoReply);
            };
            // Other reports share the collection: button presses, battery news, other slots.
            let ours = reply.len() > at + 2
                && reply[at] == request[0]
                && (self.shape == Shape::Vanguard || reply[0] == slot);
            if ours {
                return match reply[at + 1] {
                    0 => Ok(reply[at + 2..].to_vec()),
                    status => Err(CorsairError::Refused(status)),
                };
            }
            if left.is_zero() {
                self.late.set(true);
                return Err(CorsairError::NoReply);
            }
        }
    }

    fn get_from(&self, slot: u8, property: u8) -> Result<u16, CorsairError> {
        word(&self.ask(slot, &[GET, property])?, 0).ok_or(CorsairError::Garbled)
    }

    fn get(&self, property: u8) -> Result<u16, CorsairError> {
        self.get_from(self.key.1, property)
    }

    fn set_on(&self, slot: u8, property: u8, value: u16) -> Result<(), CorsairError> {
        let [low, high] = value.to_le_bytes();
        self.ask(slot, &[SET, property, 0, low, high]).map(drop)
    }

    fn set(&self, property: u8, value: u16) -> Result<(), CorsairError> {
        self.set_on(self.key.1, property, value)
    }

    fn mode(&self) -> Result<u16, CorsairError> {
        // One byte; what follows it isn't part of it.
        self.get(MODE).map(|m| m & 0xff)
    }

    /// The mode, after finishing AnyGear's own way back to mode 1 if that is still owed.
    fn settled_mode(&self) -> Result<u16, CorsairError> {
        let mode = self.mode()?;
        if mode == SOFTWARE && lock(&OWED).contains(&self.key) {
            self.go_back();
            return self.mode();
        }
        lock(&OWED).retain(|k| *k != self.key);
        Ok(mode)
    }

    /// Back to mode 1. Tried a few times, because staying in mode 2 costs the person buttons.
    fn go_back(&self) {
        for _ in 0..3 {
            let set = self.set(MODE, HARDWARE);
            let back = matches!(self.mode(), Ok(HARDWARE));
            if self.wireless() {
                let _ = self.set_on(0, MODE, HARDWARE);
            }
            if back {
                lock(&OWED).retain(|k| *k != self.key);
                return;
            }
            if matches!(set, Err(CorsairError::Io(_))) {
                return;
            }
        }
    }

    /// Does `work` in mode 2, then goes back to mode 1 whatever happened.
    fn driving<R>(
        &self,
        work: impl FnOnce() -> Result<R, CorsairError>,
    ) -> Result<R, CorsairError> {
        if self.settled_mode()? != HARDWARE {
            return Err(CorsairError::InUse);
        }
        lock(&OWED).push(self.key);
        // Other programs put the receiver in mode 2 as well before changing what's behind it.
        if self.wireless() {
            let _ = self.set_on(0, MODE, SOFTWARE);
        }
        let done = self.set(MODE, SOFTWARE).and_then(|_| work());
        self.go_back();
        done
    }

    /// A value that some devices only give in mode 2, where it is then kept for a while.
    fn settled_get(&self, property: u8) -> Result<u16, CorsairError> {
        match self.get(property) {
            Err(CorsairError::Refused(status)) => self
                .kept(property, || {
                    self.driving(|| self.get(property)).map(|v| vec![v])
                })?
                .and_then(|v| v.first().copied())
                .ok_or(CorsairError::Refused(status)),
            other => other,
        }
    }

    /// `read`'s answer, or the one from a moment ago. Refusals are kept too; silence isn't.
    fn kept(
        &self,
        what: u8,
        read: impl FnOnce() -> Result<Vec<u16>, CorsairError>,
    ) -> Result<Option<Vec<u16>>, CorsairError> {
        let key = (self.key, what);
        if let Some((at, value)) = lock(&KEPT).get(&key) {
            if at.elapsed() < KEEP {
                return Ok(value.clone());
            }
        }
        let value = match read() {
            Ok(value) => Some(value),
            Err(CorsairError::Refused(_) | CorsairError::Garbled) => None,
            Err(e) => return Err(e),
        };
        lock(&KEPT).insert(key, (Instant::now(), value.clone()));
        Ok(value)
    }

    fn forget(&self) {
        lock(&KEPT).retain(|(key, _), _| *key != self.key);
    }

    fn open_file(&self, handle: u8, file: u16) -> Result<(), CorsairError> {
        let [low, high] = file.to_le_bytes();
        let open = || self.ask(self.key.1, &[OPEN, handle, low, high]).map(drop);
        match open() {
            // Left open by something before us.
            Err(CorsairError::Refused(3)) => {
                self.close_file(handle);
                open()
            }
            other => other,
        }
    }

    fn close_file(&self, handle: u8) {
        for _ in 0..2 {
            match self.ask(self.key.1, &[CLOSE, 1, handle]) {
                Err(CorsairError::NoReply) => {}
                _ => return,
            }
        }
    }

    fn file_length(&self, handle: u8) -> Result<usize, CorsairError> {
        let reply = self.ask(self.key.1, &[LENGTH, handle])?;
        match reply.get(2..6) {
            Some(&[a, b, c, d]) => Ok(u32::from_le_bytes([a, b, c, d]) as usize),
            _ => Err(CorsairError::Garbled),
        }
    }

    fn read_file(&self, file: u16) -> Result<Vec<u8>, CorsairError> {
        const HANDLE: u8 = 0;
        self.open_file(HANDLE, file)?;
        let read = || {
            let length = self.file_length(HANDLE)?;
            if length == 0 || length > FILE_MAX {
                return Err(CorsairError::Garbled);
            }
            let mut out = Vec::with_capacity(length);
            while out.len() < length {
                let part = self.ask(self.key.1, &[READ, HANDLE])?;
                let take = part.len().min(length - out.len());
                out.extend_from_slice(&part[..take]);
            }
            Ok(out)
        };
        let result = read();
        self.close_file(HANDLE);
        result
    }

    /// Overwrites a file with one as long, without reading it back.
    fn write_file(&self, file: u16, data: &[u8]) -> Result<(), CorsairError> {
        const HANDLE: u8 = 1;
        self.open_file(HANDLE, file)?;
        let write = || {
            if self.file_length(HANDLE)? != data.len() {
                return Err(CorsairError::Garbled);
            }
            let (length, at) = self.shape.layout();
            // After the command and handle; the first report also carries the length.
            let room = length - at - 2;
            let (first, rest) = data.split_at(data.len().min(room - 4));
            let mut request = vec![WRITE, HANDLE];
            request.extend((data.len() as u32).to_le_bytes());
            request.extend(first);
            self.ask(self.key.1, &request)?;
            for part in rest.chunks(room) {
                let mut request = vec![WRITE_ON, HANDLE];
                request.extend(part);
                self.ask(self.key.1, &request)?;
            }
            Ok(())
        };
        let result = write();
        self.close_file(HANDLE);
        result
    }

    /// The saved profile's header, and its settings table's file number and content.
    fn profile(&self) -> Result<(Vec<u8>, u16, Vec<u8>), CorsairError> {
        let header = self.read_file(HEADER_FILE)?;
        if word(&header, 0) != Some(HEADER_MAGIC) {
            return Err(CorsairError::Garbled);
        }
        let file = word(&header, 8).ok_or(CorsairError::Garbled)?;
        // Profile files are numbered from 0x6D00 or so; the low ones are the mouse's own.
        if file < 0x0100 {
            return Err(CorsairError::Garbled);
        }
        let table = self.read_file(file)?;
        if entries(&table).is_none() {
            return Err(CorsairError::Garbled);
        }
        Ok((header, file, table))
    }

    /// Slot and DPI of each step that is on, flattened.
    fn steps(&self) -> Result<Option<Vec<u16>>, CorsairError> {
        self.kept(STEPS, || {
            let (_, _, table) = self.driving(|| self.profile())?;
            let steps = steps(&table).ok_or(CorsairError::Garbled)?;
            Ok(steps
                .into_iter()
                .flat_map(|(slot, dpi)| [slot, dpi])
                .collect())
        })
    }

    fn save_steps(&self, dpis: &[u16]) -> Result<(), CorsairError> {
        self.driving(|| {
            let (header, file, table) = self.profile()?;
            let slots = steps(&table).ok_or(CorsairError::Garbled)?;
            if slots.len() != dpis.len() {
                return Err(CorsairError::Invalid);
            }
            let mut next = table.clone();
            for ((slot, _), dpi) in slots.iter().zip(dpis) {
                for id in [STEP_X + slot * 2, STEP_X + slot * 2 + 1] {
                    let at = find_entry(&next, id).ok_or(CorsairError::Garbled)?;
                    next[at..at + 4].copy_from_slice(&u32::from(*dpi).to_le_bytes());
                }
            }
            if next == table {
                return Ok(());
            }
            let mut raised = header.clone();
            let revision = word(&header, 2).ok_or(CorsairError::Garbled)?;
            raised[2..4].copy_from_slice(&revision.checked_add(1).unwrap_or(1).to_le_bytes());
            let store = |file: u16, data: &[u8]| -> bool {
                self.write_file(file, data).is_ok()
                    && self.read_file(file).is_ok_and(|now| now == data)
            };
            if store(file, &next) && store(HEADER_FILE, &raised) {
                return Ok(());
            }
            if store(file, &table) && store(HEADER_FILE, &header) {
                Err(CorsairError::NotKept)
            } else {
                Err(CorsairError::Lost)
            }
        })
    }
}

/// How many entries a settings table has, if it is one and is whole.
fn entries(table: &[u8]) -> Option<usize> {
    let count = usize::from(word(table, 2)?);
    (word(table, 0) == Some(TABLE_MAGIC) && 4 + count * 6 <= table.len()).then_some(count)
}

/// Where the value of entry `id` starts.
fn find_entry(table: &[u8], id: u16) -> Option<usize> {
    (0..entries(table)?)
        .map(|i| 4 + i * 6)
        .find(|at| word(table, *at) == Some(id))
        .map(|at| at + 2)
}

/// The DPI steps that are on: their slot and X DPI.
fn steps(table: &[u8]) -> Option<Vec<(u16, u16)>> {
    let on = word(table, find_entry(table, STEPS_ON)?)?;
    let steps: Vec<_> = (0..MAX_STEPS)
        .filter(|slot| on & (1 << slot) != 0)
        .filter_map(|slot| {
            find_entry(table, STEP_X + slot * 2 + 1)?;
            Some((slot, word(table, find_entry(table, STEP_X + slot * 2)?)?))
        })
        .collect();
    let sound = !steps.is_empty() && steps.iter().all(|(_, d)| (DPI_MIN..=DPI_MAX).contains(d));
    sound.then_some(steps)
}

/// Finds what is paired to a receiver, asking only for product IDs.
pub fn paired<T: Transport>(receiver: &Corsair<T>) -> Result<Paired, CorsairError> {
    let product = receiver.key.0;
    let known = lock(&SEEN).get(&product).copied();
    let id = |slot: u8| match receiver.get_from(slot, PRODUCT) {
        Ok(id) if id != 0 && id != 0xffff => Ok(Some(id)),
        Ok(_) | Err(CorsairError::NoReply | CorsairError::Refused(_)) => Ok(None),
        Err(e) => Err(e),
    };
    let found = |slot, product_id| {
        lock(&SEEN).insert(product, (slot, product_id));
        Ok(Paired::Device { slot, product_id })
    };
    if let Some((slot, before)) = known {
        // Asleep it doesn't answer, and is taken for the one that was there.
        return found(slot, id(slot)?.unwrap_or(before));
    }
    let slots = match receiver.get_from(0, PAIRED) {
        Ok(bits) if bits & 0xfe != 0 => bits,
        // Nothing awake, or it doesn't say: the first slot is what a mouse on its own gets.
        Ok(_) | Err(CorsairError::Refused(_)) => 0b10,
        Err(e) => return Err(e),
    };
    for slot in (1..8).filter(|s| slots & (1 << s) != 0) {
        if let Some(product_id) = id(slot)? {
            return found(slot, product_id);
        }
    }
    Ok(match product {
        // Its own receiver: it can only be the Ironclaw. Not remembered until it answers.
        IRONCLAW_RECEIVER => Paired::Device {
            slot: 1,
            product_id: IRONCLAW,
        },
        _ => Paired::Silent,
    })
}

fn zone(id: &str, tenths: u16) -> CapabilityState {
    CapabilityState::Lighting {
        zones: vec![LightZone {
            id: id.into(),
            effect: 0,
            // Colours and effects are the ones saved on the device; AnyGear only dims them.
            effects: Vec::new(),
            brightness: (tenths.min(1000) / 10) as u8,
            brightness_max: 100,
            speed: 0,
            speed_max: 0,
            color: [255, 255, 255],
            colorful: false,
        }],
    }
}

/// Everything AnyGear shows, and why something is missing.
pub fn read_all<T: Transport>(
    device: &Corsair<T>,
) -> Result<(Vec<CapabilityState>, Option<&'static str>), CorsairError> {
    let mode = match device.settled_mode() {
        // A receiver answers for a mouse that is asleep.
        Err(CorsairError::Refused(_)) if device.wireless() => return Err(CorsairError::NoReply),
        other => other?,
    };
    let mouse = device.shape == Shape::Mouse;
    let mut caps = Vec::new();
    // A property the device refuses is left out; one that goes unanswered means it fell asleep.
    let optional = |value: Result<u16, CorsairError>| match value {
        Ok(v) => Ok(Some(v)),
        Err(CorsairError::Refused(_) | CorsairError::InUse) => Ok(None),
        Err(e) => Err(e),
    };
    if let Some(tenths) = optional(device.get(BATTERY))? {
        let status = optional(device.get(BATTERY_STATUS))?.map(|s| s & 0xff);
        caps.push(CapabilityState::Battery {
            percent: Some((tenths / 10).min(100) as u8),
            // 1 charging, 2 running on it, 3 full on the cable.
            charging: matches!(status, Some(1 | 3)),
        });
    }
    if mouse {
        let steps = match device.steps() {
            Err(CorsairError::InUse) => None,
            other => other?,
        };
        if let Some(steps) = steps {
            let in_use = optional(device.get(STEP_IN_USE))?.map(|s| s & 0xff);
            let steps: Vec<_> = steps.chunks(2).map(|s| (s[0], s[1])).collect();
            let now = steps.iter().position(|(slot, _)| Some(*slot) == in_use);
            caps.push(CapabilityState::DpiStages {
                stages: steps.iter().map(|(_, dpi)| *dpi).collect(),
                default: now.unwrap_or(0) as u8,
                shift: now.unwrap_or(0) as u8,
                min: DPI_MIN,
                max: DPI_MAX,
                step: DPI_STEP,
                choices: Vec::new(),
                fixed: true,
            });
        }
    }
    if let Some(number) = optional(device.settled_get(RATE))? {
        let choices = if mouse { &RATES[..MOUSE_RATES] } else { &RATES };
        let number = usize::from(number & 0xff);
        caps.push(CapabilityState::PollingRate {
            hz: number.checked_sub(1).and_then(|i| RATES.get(i)).copied(),
            choices: choices.to_vec(),
            // Changing it through a receiver isn't known to work.
            changeable: mode == HARDWARE && !device.wireless(),
        });
    }
    if let Some(tenths) = optional(device.settled_get(BRIGHTNESS))? {
        caps.push(zone(if mouse { MOUSE_ZONE } else { KEYBOARD_ZONE }, tenths));
    }
    Ok((caps, (mode != HARDWARE).then_some(IN_USE_NOTICE)))
}

/// Makes a change and checks the device kept it.
pub fn apply<T: Transport>(
    device: &Corsair<T>,
    value: &CapabilityValue,
) -> Result<(), CorsairError> {
    let mouse = device.shape == Shape::Mouse;
    let (property, number) = match value {
        CapabilityValue::PollingRate(_) if device.wireless() => {
            return Err(CorsairError::NeedsCable)
        }
        CapabilityValue::PollingRate(hz) => {
            let rates = if mouse { &RATES[..MOUSE_RATES] } else { &RATES };
            let at = rates.iter().position(|r| r == hz);
            (RATE, at.ok_or(CorsairError::Invalid)? as u16 + 1)
        }
        CapabilityValue::Lighting { brightness, .. } if *brightness <= 100 => {
            (BRIGHTNESS, u16::from(*brightness) * 10)
        }
        CapabilityValue::DpiStages { stages, .. }
            if mouse && stages.iter().all(|d| (DPI_MIN..=DPI_MAX).contains(d)) =>
        {
            let saved = device.save_steps(stages);
            device.forget();
            saved?;
            // Back in mode 1 the mouse should be using what was saved.
            let live = device.get(DPI_X);
            return match live {
                Ok(dpi) if !stages.contains(&dpi) => Err(CorsairError::OtherProfile),
                _ => Ok(()),
            };
        }
        _ => return Err(CorsairError::Invalid),
    };
    let sent = device.driving(|| device.set(property, number));
    device.forget();
    match sent {
        // A new polling rate restarts the device, sometimes before it has answered. What it
        // reads as once it is back says whether it took.
        Err(CorsairError::Io(_) | CorsairError::NoReply) if property == RATE => return Ok(()),
        other => other?,
    }
    match device.settled_get(property) {
        Ok(now) if property == RATE && now & 0xff != number => Err(CorsairError::NotKept),
        Ok(now) if property == BRIGHTNESS && now != number => Err(CorsairError::NotKept),
        Err(_) if property == RATE => Ok(()),
        Err(e) => Err(e),
        Ok(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;
    use std::collections::VecDeque;

    /// What iCUE wrote to a real Ironclaw's settings table (OpenMouse's recording): steps of
    /// 1234, 1500 and 3000 DPI, all on.
    const TABLE_REPORTS: [&str; 2] = [
        "0806016400000 03dd410000700000000000800000000004900000 0ff002300d20400002400d20400002f00ffffff002500dc0500002600dc0500003000ffffff",
        "080701002700b80b00002800b80b00003100ffffff002d00900100002e00900100003400 00ffff001f0007000080",
    ];

    fn hex(text: &str) -> Vec<u8> {
        let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        digits
            .chunks(2)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
            .collect()
    }

    fn table() -> Vec<u8> {
        let mut out = hex(TABLE_REPORTS[0])[7..].to_vec();
        out.extend(&hex(TABLE_REPORTS[1])[3..]);
        out.truncate(100);
        out
    }

    fn header(revision: u16) -> Vec<u8> {
        let mut out = hex("1ef1 0000 0000 676d 6b6d 616d 6a6d 686d");
        out[2..4].copy_from_slice(&revision.to_le_bytes());
        out.resize(0x38, 0);
        out
    }

    /// A mouse, or a receiver with one in slot 1, that behaves as the real Ironclaw did:
    /// changes and files only in mode 2.
    struct State {
        slot: u8,
        mode: u16,
        receiver_mode: u16,
        asleep: bool,
        /// Drops file writes, as a mouse that doesn't keep them.
        forgetful: bool,
        /// The live DPI follows another profile.
        elsewhere: bool,
        props: BTreeMap<u8, u16>,
        files: BTreeMap<u16, Vec<u8>>,
        open: BTreeMap<u8, (u16, usize)>,
        replies: VecDeque<Vec<u8>>,
        writes: Vec<Vec<u8>>,
        modes: Vec<u16>,
    }

    struct Fake(Mutex<State>);

    impl Fake {
        fn new(slot: u8) -> Self {
            Fake(Mutex::new(State {
                slot,
                mode: HARDWARE,
                receiver_mode: HARDWARE,
                asleep: false,
                forgetful: false,
                elsewhere: false,
                props: BTreeMap::from([
                    (RATE, 4),
                    (BRIGHTNESS, 660),
                    (BATTERY, 805),
                    (BATTERY_STATUS, 2),
                    (PRODUCT, IRONCLAW),
                    (STEP_IN_USE, 1),
                ]),
                files: BTreeMap::from([(HEADER_FILE, header(0x6a)), (0x6d6b, table())]),
                open: BTreeMap::new(),
                replies: VecDeque::new(),
                writes: Vec::new(),
                modes: Vec::new(),
            }))
        }

        fn state(&self) -> std::sync::MutexGuard<'_, State> {
            lock(&self.0)
        }
    }

    impl State {
        fn answer(&mut self, slot: u8, r: &[u8]) -> Option<(u8, Vec<u8>)> {
            if slot != self.slot {
                // The receiver itself.
                return Some(match (r[0], r[1]) {
                    (GET, MODE) => (0, vec![self.receiver_mode as u8]),
                    (SET, MODE) => {
                        self.receiver_mode = r[3].into();
                        (0, vec![])
                    }
                    (GET, PAIRED) => (0, vec![if self.asleep { 0 } else { 2 }]),
                    _ => (5, vec![]),
                });
            }
            if self.asleep {
                return None;
            }
            let live = self.mode == SOFTWARE;
            Some(match r[0] {
                GET => {
                    let on = usize::from(self.props[&STEP_IN_USE]);
                    let dpi = steps(&self.files[&0x6d6b]).map_or(0, |s| s[on].1);
                    match r[1] {
                        MODE => (0, vec![self.mode as u8]),
                        DPI_X if self.elsewhere => (0, 640u16.to_le_bytes().to_vec()),
                        DPI_X => (0, dpi.to_le_bytes().to_vec()),
                        p => match self.props.get(&p) {
                            Some(v) => (0, v.to_le_bytes().to_vec()),
                            None => (5, vec![]),
                        },
                    }
                }
                SET if r[1] == MODE => {
                    self.mode = r[3].into();
                    self.modes.push(self.mode);
                    (0, vec![])
                }
                _ if !live => (3, vec![]),
                SET => {
                    self.props.insert(r[1], u16::from_le_bytes([r[3], r[4]]));
                    (0, vec![])
                }
                OPEN => {
                    let file = u16::from_le_bytes([r[2], r[3]]);
                    if self.open.contains_key(&r[1]) || !self.files.contains_key(&file) {
                        (3, vec![])
                    } else {
                        self.open.insert(r[1], (file, 0));
                        (0, vec![])
                    }
                }
                CLOSE => {
                    self.open.remove(&r[2]);
                    (0, vec![])
                }
                LENGTH => {
                    let (file, _) = self.open[&r[1]];
                    let mut out = vec![0x08, 0x0e];
                    out.extend((self.files[&file].len() as u32).to_le_bytes());
                    (0, out)
                }
                READ => {
                    let (file, at) = self.open[&r[1]];
                    let data = &self.files[&file];
                    let end = data.len().min(at + 61);
                    self.open.insert(r[1], (file, end));
                    (0, data[at..end].to_vec())
                }
                WRITE | WRITE_ON => {
                    let (file, at) = self.open[&r[1]];
                    let data = if r[0] == WRITE { &r[6..63] } else { &r[2..63] };
                    let total = self.files[&file].len();
                    let end = total.min(at + data.len());
                    if !self.forgetful {
                        self.files.get_mut(&file).unwrap()[at..end]
                            .copy_from_slice(&data[..end - at]);
                    }
                    self.open.insert(r[1], (file, end));
                    (0, vec![])
                }
                _ => (5, vec![]),
            })
        }
    }

    impl Transport for Fake {
        fn write(&self, report: &[u8]) -> io::Result<()> {
            assert_eq!((report.len(), report[0]), (65, 0));
            assert_eq!(report[1] & 0xf8, 0x08);
            let mut s = self.state();
            s.writes.push(report[1..].to_vec());
            let slot = report[1] & 7;
            if let Some((status, value)) = s.answer(slot, &report[2..]) {
                // Something else on the collection first, as a real one sends.
                s.replies.push_back(vec![3, 0, 1, 0, 0, 0, 0, 0]);
                let mut reply = vec![slot, report[2], status];
                reply.extend(value);
                reply.resize(64, 0);
                s.replies.push_back(reply);
            }
            Ok(())
        }

        fn read(&self, _: Duration) -> io::Result<Option<Vec<u8>>> {
            Ok(self.state().replies.pop_front())
        }
    }

    /// What AnyGear remembers is kept by product ID, so each test makes up its own.
    fn cable(id: u16) -> Corsair<Fake> {
        Corsair::new(Fake::new(0), Shape::Mouse, id)
    }

    fn stages(caps: &[CapabilityState]) -> Option<(Vec<u16>, u8)> {
        caps.iter().find_map(|c| match c {
            CapabilityState::DpiStages {
                stages, default, ..
            } => Some((stages.clone(), *default)),
            _ => None,
        })
    }

    fn dpis(dpis: &[u16]) -> CapabilityValue {
        CapabilityValue::DpiStages {
            stages: dpis.to_vec(),
            default: 0,
            shift: 0,
        }
    }

    fn light(brightness: u8) -> CapabilityValue {
        CapabilityValue::Lighting {
            zone: MOUSE_ZONE.into(),
            effect: 0,
            brightness,
            speed: 0,
            color: [0, 0, 0],
            colorful: false,
        }
    }

    #[test]
    fn a_mouse_by_cable_is_read_and_left_in_its_own_mode() {
        let mouse = cable(1);
        let (caps, notice) = read_all(&mouse).unwrap();
        assert_eq!(notice, None);
        assert_eq!(stages(&caps), Some((vec![1234, 1500, 3000], 1)));
        assert!(caps.contains(&CapabilityState::Battery {
            percent: Some(80),
            charging: false
        }));
        assert!(caps.contains(&CapabilityState::PollingRate {
            hz: Some(1000),
            choices: vec![125, 250, 500, 1000],
            changeable: true
        }));
        assert!(caps.contains(&zone(MOUSE_ZONE, 660)));
        assert_eq!(mouse.transport.state().modes, [SOFTWARE, HARDWARE]);
        // Reading again a few seconds later doesn't switch it.
        read_all(&mouse).unwrap();
        assert_eq!(mouse.transport.state().modes, [SOFTWARE, HARDWARE]);
    }

    #[test]
    fn dpi_steps_are_saved_with_the_very_reports_icue_sends() {
        let mouse = cable(2);
        {
            let mut s = mouse.transport.state();
            let t = s.files.get_mut(&0x6d6b).unwrap();
            for id in [STEP_X, STEP_X + 1] {
                let at = find_entry(t, id).unwrap();
                t[at..at + 2].copy_from_slice(&800u16.to_le_bytes());
            }
        }
        apply(&mouse, &dpis(&[1234, 1500, 3000])).unwrap();
        let s = mouse.transport.state();
        for report in TABLE_REPORTS {
            let mut report = hex(report);
            report.resize(64, 0);
            assert!(s.writes.contains(&report), "{report:02x?}");
        }
        assert_eq!(s.files[&0x6d6b], table());
        assert_eq!(s.files[&HEADER_FILE], header(0x6b), "only its revision");
        assert_eq!(s.mode, HARDWARE);
        assert!(s.open.is_empty());
        // Only the profile's header and settings table are ever opened.
        let opened = |w: &&Vec<u8>| w[1] == OPEN;
        assert!(s
            .writes
            .iter()
            .filter(opened)
            .all(|w| [HEADER_FILE, 0x6d6b].contains(&word(w, 3).unwrap())));
    }

    #[test]
    fn a_change_that_does_not_land_is_reported_and_nothing_is_lost() {
        let mouse = cable(3);
        mouse.transport.state().forgetful = true;
        let e = apply(&mouse, &dpis(&[800, 1500, 3000])).unwrap_err();
        assert!(matches!(e, CorsairError::NotKept), "{e}");
        let s = mouse.transport.state();
        assert_eq!(s.files[&0x6d6b], table());
        assert_eq!(s.mode, HARDWARE);
    }

    #[test]
    fn another_profile_in_use_is_said() {
        let mouse = cable(4);
        mouse.transport.state().elsewhere = true;
        let e = apply(&mouse, &dpis(&[800, 1500, 3000])).unwrap_err();
        assert!(matches!(e, CorsairError::OtherProfile), "{e}");
    }

    #[test]
    fn a_profile_that_does_not_look_right_is_not_written() {
        let mouse = cable(5);
        mouse.transport.state().files.get_mut(&0x6d6b).unwrap()[0] = 0;
        assert!(apply(&mouse, &dpis(&[800, 1500, 3000])).is_err());
        assert!(!mouse.transport.state().writes.iter().any(|w| w[1] == WRITE));
        // The page still shows the rest.
        let (caps, _) = read_all(&mouse).unwrap();
        assert_eq!(stages(&caps), None);
        assert_eq!(caps.len(), 3);
        // As many steps as the mouse has on, and within its range.
        let mouse = cable(6);
        assert!(apply(&mouse, &dpis(&[800, 1500])).is_err());
        assert!(apply(&mouse, &dpis(&[800, 1500, 20000])).is_err());
        assert!(!mouse.transport.state().writes.iter().any(|w| w[1] == WRITE));
    }

    #[test]
    fn brightness_and_polling_rate_stay_after_the_mode_goes_back() {
        let mouse = cable(7);
        apply(&mouse, &light(40)).unwrap();
        apply(&mouse, &CapabilityValue::PollingRate(500)).unwrap();
        assert!(apply(&mouse, &CapabilityValue::PollingRate(8000)).is_err());
        let s = mouse.transport.state();
        assert_eq!((s.props[&BRIGHTNESS], s.props[&RATE]), (400, 3));
        assert_eq!(s.mode, HARDWARE);
    }

    #[test]
    fn a_device_icue_is_driving_is_left_alone() {
        let mouse = cable(8);
        mouse.transport.state().mode = SOFTWARE;
        let (caps, notice) = read_all(&mouse).unwrap();
        assert_eq!(notice, Some(IN_USE_NOTICE));
        assert_eq!(stages(&caps), None);
        let e = apply(&mouse, &light(40)).unwrap_err();
        assert!(matches!(e, CorsairError::InUse));
        let s = mouse.transport.state();
        assert!(s.modes.is_empty());
        assert!(s.writes.iter().all(|w| w[1] == GET));
    }

    #[test]
    fn a_mode_anygear_left_behind_is_put_right() {
        let mouse = cable(9);
        lock(&OWED).push(mouse.key);
        mouse.transport.state().mode = SOFTWARE;
        let (_, notice) = read_all(&mouse).unwrap();
        assert_eq!(notice, None);
        assert_eq!(mouse.transport.state().mode, HARDWARE);
        assert!(!lock(&OWED).contains(&mouse.key));
    }

    #[test]
    fn a_receiver_finds_its_mouse_and_passes_changes_on() {
        let receiver = Corsair::new(Fake::new(1), Shape::Mouse, 0x1bdc);
        let there = Paired::Device {
            slot: 1,
            product_id: IRONCLAW,
        };
        assert_eq!(paired(&receiver).unwrap(), there);
        let mouse = receiver.through(1);
        let (caps, notice) = read_all(&mouse).unwrap();
        assert_eq!(notice, None);
        assert!(stages(&caps).is_some());
        assert!(!caps.iter().any(|c| matches!(
            c,
            CapabilityState::PollingRate {
                changeable: true,
                ..
            }
        )));
        apply(&mouse, &light(40)).unwrap();
        let e = apply(&mouse, &CapabilityValue::PollingRate(500)).unwrap_err();
        assert!(matches!(e, CorsairError::NeedsCable));
        {
            let s = mouse.transport.state();
            assert_eq!((s.mode, s.receiver_mode), (HARDWARE, HARDWARE));
            assert_eq!(s.props[&BRIGHTNESS], 400);
        }
        // Asleep, it is still known, and says so.
        mouse.transport.state().asleep = true;
        assert!(matches!(read_all(&mouse), Err(CorsairError::NoReply)));
        assert_eq!(paired(&mouse).unwrap(), there);
    }

    #[test]
    fn a_receiver_whose_mouse_never_woke() {
        for (id, expected) in [
            (
                IRONCLAW_RECEIVER,
                Paired::Device {
                    slot: 1,
                    product_id: IRONCLAW,
                },
            ),
            (0x2b00, Paired::Silent),
        ] {
            let receiver = Corsair::new(Fake::new(1), Shape::Mouse, id);
            receiver.transport.state().asleep = true;
            assert_eq!(paired(&receiver).unwrap(), expected);
            assert_eq!(lock(&SEEN).get(&id), None);
            assert!(receiver
                .transport
                .state()
                .writes
                .iter()
                .all(|w| w[1] == GET));
        }
    }

    #[test]
    fn a_vanguard_speaks_in_long_reports() {
        let exchange = |request: &[u8], status: u8, value: &[u8]| {
            let mut out = vec![0u8; 1025];
            out[2] = 1;
            out[4..4 + request.len()].copy_from_slice(request);
            let mut reply = vec![0, 1, 0, request[0], status];
            reply.extend(value);
            reply.resize(1024, 0);
            (out, vec![reply])
        };
        let set = |property, value: u16| {
            let [low, high] = value.to_le_bytes();
            exchange(&[SET, property, 0, low, high], 0, &[])
        };
        let get = |property, value: u16| exchange(&[GET, property], 0, &value.to_le_bytes());
        let keyboard = Corsair::new(
            MockTransport::new(vec![
                get(MODE, HARDWARE),
                exchange(&[GET, BATTERY], 5, &[]),
                get(RATE, 7),
                // Refused in mode 1, so read in mode 2.
                exchange(&[GET, BRIGHTNESS], 3, &[]),
                get(MODE, HARDWARE),
                set(MODE, SOFTWARE),
                get(BRIGHTNESS, 1000),
                set(MODE, HARDWARE),
                get(MODE, HARDWARE),
                // The change, which the keyboard then doesn't keep.
                get(MODE, HARDWARE),
                set(MODE, SOFTWARE),
                set(BRIGHTNESS, 500),
                set(MODE, HARDWARE),
                get(MODE, HARDWARE),
                get(BRIGHTNESS, 1000),
            ]),
            Shape::Vanguard,
            0x2b0d,
        );
        let (caps, notice) = read_all(&keyboard).unwrap();
        assert_eq!(notice, None);
        assert_eq!(
            caps,
            [
                CapabilityState::PollingRate {
                    hz: Some(8000),
                    choices: RATES.to_vec(),
                    changeable: true
                },
                zone(KEYBOARD_ZONE, 1000),
            ]
        );
        assert!(apply(&keyboard, &dpis(&[800])).is_err());
        let e = apply(&keyboard, &light(50)).unwrap_err();
        assert!(matches!(e, CorsairError::NotKept), "{e}");
        assert!(keyboard.transport.finished());
    }

    #[test]
    fn the_right_collection_is_asked_first() {
        let at = |interface_number, usage_page, usage, path: &str| DeviceInterface {
            interface_number,
            usage_page,
            usage,
            path: path.into(),
        };
        let all = [
            at(0, 1, 6, "keys"),
            at(2, PAGE, 2, "input"),
            at(1, PAGE, 2, "same"),
            at(1, PAGE, 1, "same"),
        ];
        let paths = |shape| {
            candidates(&all, shape)
                .iter()
                .map(|i| i.path.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(paths(Shape::Mouse), ["same", "input"]);
        assert_eq!(paths(Shape::Vanguard), ["input", "same"]);
    }
}
