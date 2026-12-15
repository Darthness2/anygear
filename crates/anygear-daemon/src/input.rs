//! Macros' link to the keyboard: catching the trigger keys (F13 to F24) before apps see them,
//! and pressing keys and mouse buttons when a macro plays.
//!
//! Windows uses a low-level keyboard hook and SendInput; Linux on X11 grabs the keys and plays
//! through the XTEST extension. Neither needs administrator rights. Only the twelve trigger keys
//! are looked at, and only while a macro uses them: everything else typed passes untouched and
//! is never read.

use std::sync::atomic::AtomicU16;
use std::sync::Arc;

use anygear_core::macros::Injector;

/// The trigger keys in use, as bits: bit 0 is F13.
pub type Bound = Arc<AtomicU16>;

/// Starts watching for trigger keys on a thread of its own; `on_trigger` gets F13 to F24 as
/// HID usages. `Err` says, for people, why macros can't be triggered here.
pub fn listen(bound: Bound, on_trigger: Box<dyn Fn(u8) + Send + Sync>) -> Result<(), String> {
    imp::listen(bound, on_trigger)
}

/// What presses keys and buttons for a macro.
pub fn injector() -> Result<Box<dyn Injector>, String> {
    imp::injector()
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;

    const LATER: &str =
        "Macros don't work on this system yet. They work on Windows and on Linux with X11.";

    pub fn listen(_: Bound, _: Box<dyn Fn(u8) + Send + Sync>) -> Result<(), String> {
        Err(LATER.into())
    }

    pub fn injector() -> Result<Box<dyn Injector>, String> {
        Err(LATER.into())
    }
}

/// Windows virtual-key codes for HID keyboard usages, and whether each is an "extended" key.
#[cfg(any(windows, test))]
pub fn windows_key(usage: u8) -> Option<(u16, bool)> {
    let vk: u16 = match usage {
        0x04..=0x1d => 0x41 + u16::from(usage - 0x04),
        0x1e..=0x26 => 0x31 + u16::from(usage - 0x1e),
        0x27 => 0x30,
        0x28 => 0x0d,
        0x29 => 0x1b,
        0x2a => 0x08,
        0x2b => 0x09,
        0x2c => 0x20,
        0x2d => 0xbd,
        0x2e => 0xbb,
        0x2f => 0xdb,
        0x30 => 0xdd,
        0x31 | 0x32 => 0xdc,
        0x33 => 0xba,
        0x34 => 0xde,
        0x35 => 0xc0,
        0x36 => 0xbc,
        0x37 => 0xbe,
        0x38 => 0xbf,
        0x39 => 0x14,
        0x3a..=0x45 => 0x70 + u16::from(usage - 0x3a),
        0x46 => 0x2c,
        0x47 => 0x91,
        0x48 => 0x13,
        0x49 => 0x2d,
        0x4a => 0x24,
        0x4b => 0x21,
        0x4c => 0x2e,
        0x4d => 0x23,
        0x4e => 0x22,
        0x4f => 0x27,
        0x50 => 0x25,
        0x51 => 0x28,
        0x52 => 0x26,
        0x53 => 0x90,
        0x54 => 0x6f,
        0x55 => 0x6a,
        0x56 => 0x6d,
        0x57 => 0x6b,
        0x58 => 0x0d,
        0x59..=0x61 => 0x61 + u16::from(usage - 0x59),
        0x62 => 0x60,
        0x63 => 0x6e,
        0x64 => 0xe2,
        0x65 => 0x5d,
        0x68..=0x73 => 0x7c + u16::from(usage - 0x68),
        0xe0 => 0xa2,
        0xe1 => 0xa0,
        0xe2 => 0xa4,
        0xe3 => 0x5b,
        0xe4 => 0xa3,
        0xe5 => 0xa1,
        0xe6 => 0xa5,
        0xe7 => 0x5c,
        _ => return None,
    };
    let extended = matches!(
        usage,
        0x46 | 0x49..=0x52 | 0x54 | 0x58 | 0x65 | 0xe3 | 0xe4 | 0xe6 | 0xe7
    );
    Some((vk, extended))
}

/// Linux input event codes (as X11 uses them, minus 8) for HID keyboard usages.
#[cfg(any(target_os = "linux", test))]
pub fn linux_key(usage: u8) -> Option<u8> {
    const LETTERS: [u8; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
        45, 21, 44,
    ];
    Some(match usage {
        0x04..=0x1d => LETTERS[usize::from(usage - 0x04)],
        0x1e..=0x27 => 2 + (usage - 0x1e),
        0x28 => 28,
        0x29 => 1,
        0x2a => 14,
        0x2b => 15,
        0x2c => 57,
        0x2d => 12,
        0x2e => 13,
        0x2f => 26,
        0x30 => 27,
        0x31 | 0x32 => 43,
        0x33 => 39,
        0x34 => 40,
        0x35 => 41,
        0x36 => 51,
        0x37 => 52,
        0x38 => 53,
        0x39 => 58,
        0x3a..=0x43 => 59 + (usage - 0x3a),
        0x44 => 87,
        0x45 => 88,
        0x46 => 99,
        0x47 => 70,
        0x48 => 119,
        0x49 => 110,
        0x4a => 102,
        0x4b => 104,
        0x4c => 111,
        0x4d => 107,
        0x4e => 109,
        0x4f => 106,
        0x50 => 105,
        0x51 => 108,
        0x52 => 103,
        0x53 => 69,
        0x54 => 98,
        0x55 => 55,
        0x56 => 74,
        0x57 => 78,
        0x58 => 96,
        0x59 => 79,
        0x5a => 80,
        0x5b => 81,
        0x5c => 75,
        0x5d => 76,
        0x5e => 77,
        0x5f => 71,
        0x60 => 72,
        0x61 => 73,
        0x62 => 82,
        0x63 => 83,
        0x64 => 86,
        0x65 => 127,
        0x68..=0x73 => 183 + (usage - 0x68),
        0xe0 => 29,
        0xe1 => 42,
        0xe2 => 56,
        0xe3 => 125,
        0xe4 => 97,
        0xe5 => 54,
        0xe6 => 100,
        0xe7 => 126,
        _ => return None,
    })
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::Ordering;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, MOUSEINPUT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
        KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
    };

    use super::*;

    const VK_F13: u32 = 0x7c;

    struct Hook {
        bound: Bound,
        on_trigger: Box<dyn Fn(u8) + Send + Sync>,
    }

    static HOOK: OnceLock<Hook> = OnceLock::new();

    unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            if let Some(hook) = HOOK.get() {
                // SAFETY: for WH_KEYBOARD_LL, lparam points to a KBDLLHOOKSTRUCT.
                let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
                let index = info.vkCode.wrapping_sub(VK_F13);
                let bound = hook.bound.load(Ordering::Relaxed);
                if info.flags & LLKHF_INJECTED == 0 && index < 12 && bound & (1 << index) != 0 {
                    let message = wparam as u32;
                    if message == WM_KEYDOWN || message == WM_SYSKEYDOWN {
                        (hook.on_trigger)(anygear_core::macros::F13 + index as u8);
                    }
                    // Swallowed: no app sees a trigger key.
                    return 1;
                }
            }
        }
        // SAFETY: passing the event on, as every hook must.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    pub fn listen(bound: Bound, on_trigger: Box<dyn Fn(u8) + Send + Sync>) -> Result<(), String> {
        if HOOK.set(Hook { bound, on_trigger }).is_err() {
            return Ok(());
        }
        let (ready, started) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: the hook lives as long as this thread, whose message loop it needs.
            unsafe {
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(keyboard),
                    GetModuleHandleW(std::ptr::null()),
                    0,
                );
                let _ = ready.send(!hook.is_null());
                if hook.is_null() {
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
        match started.recv() {
            Ok(true) => Ok(()),
            _ => Err("Windows didn't let AnyGear watch for macro keys.".into()),
        }
    }

    struct Win;

    fn send(input: INPUT) -> Result<(), String> {
        // SAFETY: one fully initialised INPUT of the size given.
        let sent = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
        if sent == 1 {
            Ok(())
        } else {
            Err("Windows blocked the macro's input. An app running as administrator ignores apps that aren't.".into())
        }
    }

    impl Injector for Win {
        fn key(&mut self, key: u8, down: bool) -> Result<(), String> {
            let (vk, extended) =
                windows_key(key).ok_or("The macro has a key Windows can't press.")?;
            let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
            if extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            send(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            })
        }

        fn button(&mut self, button: u8, down: bool) -> Result<(), String> {
            // MOUSEEVENTF_ LEFTDOWN 2, RIGHTDOWN 8, MIDDLEDOWN 0x20, XDOWN 0x80; each up is twice.
            let (flag, data) = match button {
                1 => (0x0002, 0),
                2 => (0x0008, 0),
                3 => (0x0020, 0),
                4 => (0x0080, 1),
                5 => (0x0080, 2),
                _ => return Err("The macro has a mouse button Windows can't press.".into()),
            };
            send(INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data,
                        dwFlags: if down { flag } else { flag * 2 },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            })
        }
    }

    pub fn injector() -> Result<Box<dyn Injector>, String> {
        Ok(Box::new(Win))
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask, Window};
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;

    use super::*;

    const WAYLAND: &str = "Macros need an X11 session on Linux: Wayland doesn't let apps catch keys or press them for you.";

    fn wayland() -> bool {
        std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("wayland"))
    }

    fn connect() -> Result<(RustConnection, Window), String> {
        if wayland() {
            return Err(WAYLAND.into());
        }
        let (conn, screen) = x11rb::connect(None)
            .map_err(|_| "AnyGear couldn't reach the display for macros.".to_string())?;
        let root = conn
            .setup()
            .roots
            .get(screen)
            .ok_or("AnyGear couldn't reach the display for macros.")?
            .root;
        Ok((conn, root))
    }

    /// X keycode of a trigger key: evdev numbering plus 8, as every X server since evdev uses.
    fn trigger_keycode(index: u8) -> u8 {
        183 + index + 8
    }

    fn grab(conn: &RustConnection, root: Window, bits: u16, grab: bool) {
        for index in 0..12u8 {
            if bits & (1 << index) == 0 {
                continue;
            }
            let key = trigger_keycode(index);
            let _ = if grab {
                conn.grab_key(
                    true,
                    root,
                    ModMask::ANY,
                    key,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .map(drop)
            } else {
                conn.ungrab_key(key, root, ModMask::ANY).map(drop)
            };
        }
        let _ = conn.flush();
    }

    pub fn listen(bound: Bound, on_trigger: Box<dyn Fn(u8) + Send + Sync>) -> Result<(), String> {
        let (conn, root) = connect()?;
        std::thread::spawn(move || {
            let mut grabbed = 0u16;
            loop {
                let wanted = bound.load(Ordering::Relaxed);
                if wanted != grabbed {
                    grab(&conn, root, grabbed & !wanted, false);
                    grab(&conn, root, wanted & !grabbed, true);
                    grabbed = wanted;
                }
                match conn.poll_for_event() {
                    Ok(Some(Event::KeyPress(e))) => {
                        let index = e.detail.wrapping_sub(trigger_keycode(0));
                        if index < 12 && grabbed & (1 << index) != 0 {
                            on_trigger(anygear_core::macros::F13 + index);
                        }
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                    Err(_) => return,
                }
            }
        });
        Ok(())
    }

    struct XTest {
        conn: RustConnection,
        root: Window,
    }

    impl XTest {
        fn fake(&self, kind: u8, detail: u8) -> Result<(), String> {
            self.conn
                .xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, 0, 0, 0)
                .map_err(|_| "The display refused the macro's input.".to_string())?;
            self.conn
                .flush()
                .map_err(|_| "The display refused the macro's input.".to_string())
        }
    }

    impl Injector for XTest {
        fn key(&mut self, key: u8, down: bool) -> Result<(), String> {
            let code = linux_key(key).ok_or("The macro has a key X11 can't press.")?;
            // KeyPress 2, KeyRelease 3.
            self.fake(if down { 2 } else { 3 }, code + 8)
        }

        fn button(&mut self, button: u8, down: bool) -> Result<(), String> {
            let x = match button {
                1 => 1,
                2 => 3,
                3 => 2,
                4 => 8,
                5 => 9,
                _ => return Err("The macro has a mouse button X11 can't press.".into()),
            };
            // ButtonPress 4, ButtonRelease 5.
            self.fake(if down { 4 } else { 5 }, x)
        }
    }

    pub fn injector() -> Result<Box<dyn Injector>, String> {
        let (conn, root) = connect()?;
        conn.xtest_get_version(2, 2)
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or("The display doesn't let apps press keys (no XTEST).")?;
        Ok(Box::new(XTest { conn, root }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_a_macro_may_press_has_a_code_on_each_os() {
        for key in 0..=255u8 {
            if anygear_core::macros::key_allowed(key) {
                assert!(windows_key(key).is_some(), "windows {key:#x}");
                assert!(linux_key(key).is_some(), "linux {key:#x}");
            }
        }
        assert_eq!(windows_key(0x04), Some((0x41, false)));
        assert_eq!(windows_key(0x4f), Some((0x27, true)));
        assert_eq!(linux_key(0x04), Some(30));
        assert_eq!(linux_key(0x68), Some(183));
    }
}
