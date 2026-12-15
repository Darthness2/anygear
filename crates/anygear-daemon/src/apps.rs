//! Per-app profiles: which app is in front, the apps seen lately, and switching device profiles
//! when the app in front changes.
//!
//! Only the program's name is read (never window titles or anything typed), and it never
//! leaves the computer.

use std::time::Duration;

use anygear_core::profiles::clean_app;
use anygear_core::service::Switched;
use serde::Serialize;

/// How many recently seen apps the app offers to link.
const RECENT: usize = 20;
/// How often the app in front is checked.
pub const EVERY: Duration = Duration::from_secs(1);

/// What `apps.recent` returns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AppState {
    /// True once the service can see which app is in front.
    pub watching: bool,
    /// Why it can't, in words for people.
    pub reason: Option<String>,
    /// The app in front now (never AnyGear itself).
    pub current: Option<String>,
    /// Apps seen lately, most recent first.
    pub recent: Vec<String>,
    /// What the last switch did.
    pub switched: Vec<Switched>,
}

impl AppState {
    /// Notes that `app` is in front. True when it's a different app from last time, so devices
    /// should switch. AnyGear's own window never counts: opening AnyGear to edit a game's
    /// profile mustn't switch the device away from it.
    pub fn front(&mut self, app: &str) -> bool {
        let Some(app) = clean_app(app) else {
            return false;
        };
        if app.starts_with("anygear") || self.current.as_deref() == Some(app.as_str()) {
            return false;
        }
        self.recent.retain(|a| *a != app);
        self.recent.insert(0, app.clone());
        self.recent.truncate(RECENT);
        self.current = Some(app);
        true
    }
}

/// Why the app in front can't be seen.
pub type Unavailable = String;

/// Reads the app in front; keeps whatever connection the OS needs between reads.
#[derive(Default)]
pub struct Foreground {
    #[cfg(target_os = "linux")]
    x11: Option<linux::X11>,
}

impl Foreground {
    /// The program in front: a path or a name. `Ok(None)` when nothing is (a locked screen).
    pub fn read(&mut self) -> Result<Option<String>, Unavailable> {
        #[cfg(windows)]
        {
            Ok(windows::front())
        }
        #[cfg(target_os = "macos")]
        {
            Ok(macos::front())
        }
        #[cfg(target_os = "linux")]
        {
            linux::front(&mut self.x11)
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        {
            Err("Switching profiles by app isn't available on this system.".into())
        }
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    pub fn front() -> Option<String> {
        // SAFETY: plain Win32 calls; the handle is closed before returning and the buffer
        // outlives the call that fills it.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, &mut pid);
            if pid == 0 {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok =
                QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
            CloseHandle(process);
            (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::process::Command;

    fn lsappinfo(args: &[&str]) -> Option<String> {
        let out = Command::new("/usr/bin/lsappinfo")
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// `"LSExecutablePath"="/Applications/Safari.app/Contents/MacOS/Safari"` → the path.
    fn value(line: &str) -> Option<String> {
        let (_, value) = line.split_once('=')?;
        let value = value.trim().trim_matches('"');
        (!value.is_empty() && value != "[ NULL ]").then(|| value.to_string())
    }

    /// Asks Launch Services, through `lsappinfo`, which needs no permission. (NSWorkspace goes
    /// stale in a process without a run loop, like this service.)
    pub fn front() -> Option<String> {
        let asn = lsappinfo(&["front"])?;
        if asn.is_empty() || asn.contains("NULL") {
            return None;
        }
        lsappinfo(&["info", "-only", "executablepath", &asn])
            .as_deref()
            .and_then(value)
            .or_else(|| {
                lsappinfo(&["info", "-only", "name", &asn])
                    .as_deref()
                    .and_then(value)
            })
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, Window};
    use x11rb::rust_connection::RustConnection;

    pub struct X11 {
        conn: RustConnection,
        root: Window,
        active: Atom,
        pid: Atom,
    }

    impl X11 {
        fn connect() -> Option<Self> {
            let (conn, screen) = x11rb::connect(None).ok()?;
            let root = conn.setup().roots.get(screen)?.root;
            let atom = |name: &[u8]| Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom);
            let active = atom(b"_NET_ACTIVE_WINDOW")?;
            let pid = atom(b"_NET_WM_PID")?;
            Some(Self {
                conn,
                root,
                active,
                pid,
            })
        }

        fn property(&self, window: Window, name: Atom, kind: AtomEnum) -> Result<Option<u32>, ()> {
            let reply = self
                .conn
                .get_property(false, window, name, kind, 0, 1)
                .map_err(drop)?
                .reply()
                .map_err(drop)?;
            Ok(reply.value32().and_then(|mut v| v.next()))
        }

        /// The process id of the window in front. `Err` when the connection broke.
        fn front_pid(&self) -> Result<Option<u32>, ()> {
            let Some(window) = self.property(self.root, self.active, AtomEnum::WINDOW)? else {
                return Ok(None);
            };
            if window == 0 {
                return Ok(None);
            }
            // A window that closed in between gives an error, which isn't a broken connection.
            Ok(self
                .property(window, self.pid, AtomEnum::CARDINAL)
                .unwrap_or(None))
        }
    }

    fn program(pid: u32) -> Option<String> {
        std::fs::read_link(format!("/proc/{pid}/exe"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| {
                std::fs::read_to_string(format!("/proc/{pid}/comm"))
                    .ok()
                    .map(|s| s.trim().to_string())
            })
    }

    pub fn front(x11: &mut Option<X11>) -> Result<Option<String>, super::Unavailable> {
        if std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("wayland")) {
            return Err(
                "Wayland doesn't let other apps see which window is in front, so profiles can't switch by app. They can on an X11 session."
                    .into(),
            );
        }
        if x11.is_none() {
            *x11 = X11::connect();
        }
        let Some(conn) = x11.as_ref() else {
            return Err("AnyGear couldn't reach the display to see which app is in front.".into());
        };
        match conn.front_pid() {
            Ok(pid) => Ok(pid.and_then(program)),
            Err(()) => {
                // Reconnect next time.
                *x11 = None;
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_apps_and_ignores_anygear_itself() {
        let mut s = AppState::default();
        assert!(s.front(r"C:\Games\Game.exe"));
        assert!(!s.front("game.exe"), "same app again");
        assert!(!s.front(r"C:\Program Files\AnyGear\AnyGear.exe"));
        assert_eq!(s.current.as_deref(), Some("game.exe"));
        assert!(s.front("/usr/bin/firefox"));
        assert!(s.front("Game.exe"));
        assert_eq!(s.recent, ["game.exe", "firefox"]);
        for n in 0..30 {
            s.front(&format!("app{n}"));
        }
        assert_eq!(s.recent.len(), RECENT);
    }
}
