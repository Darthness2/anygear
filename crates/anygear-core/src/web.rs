//! The page around AnyGear when it runs in a browser (WebAssembly only).
//!
//! The page talks to devices through WebHID and keeps files in the browser's local storage. Calls
//! that wait (sleeping, opening a device, sending and receiving reports) suspend this code while
//! the page carries on (JavaScript Promise Integration); the page runs one request at a time, so
//! nothing here is ever entered twice. See `src/web/app/bridge.ts` for the other side.

use std::io;

#[link(wasm_import_module = "anygear")]
extern "C" {
    /// Milliseconds since the page loaded.
    pub fn now_ms() -> f64;
    /// Milliseconds since 1970.
    pub fn unix_ms() -> f64;
    /// Waits, letting the page carry on.
    pub fn sleep_ms(ms: f64);
    /// The HID interfaces this site may use, as JSON `InterfaceInfo`s. Returns the length, which
    /// may be more than `cap`: then ask again with room for it.
    pub fn hid_list(out: *mut u8, cap: usize) -> i32;
    /// Opens the interface at `path`; a handle above 0, or below 0 when it failed.
    pub fn hid_open(path: *const u8, len: usize) -> i32;
    pub fn hid_close(handle: i32);
    /// Sends one report, report ID first: 0 when sent, below 0 when it failed.
    pub fn hid_write(handle: i32, report: *const u8, len: usize) -> i32;
    /// Waits up to `timeout_ms` for one report from any of `handles`. The report's length, 0 when
    /// none came, below 0 when reading failed.
    pub fn hid_read(
        handles: *const i32,
        count: usize,
        out: *mut u8,
        cap: usize,
        timeout_ms: f64,
    ) -> i32;
    /// Sends a feature report; the first byte is the report ID. 0 when sent.
    pub fn hid_send_feature(handle: i32, report: *const u8, len: usize) -> i32;
    /// Reads feature report `id` into `out` without the report ID: its length, below 0 when
    /// reading failed.
    pub fn hid_get_feature(handle: i32, id: u8, out: *mut u8, cap: usize) -> i32;
    /// A game controller's input fields and latest input reports, as JSON (see `joystick`).
    pub fn hid_live(path: *const u8, len: usize, out: *mut u8, cap: usize) -> i32;
    /// A stored file's text: its length (more than `cap` means ask again), or -1 if there is none.
    pub fn store_read(key: *const u8, key_len: usize, out: *mut u8, cap: usize) -> i32;
    /// Stores a file's text: 0 when kept, below 0 when the browser refused (storage full).
    pub fn store_write(key: *const u8, key_len: usize, text: *const u8, text_len: usize) -> i32;
    pub fn store_remove(key: *const u8, key_len: usize);
    /// What went wrong in the last failed call, in words for people.
    pub fn last_error(out: *mut u8, cap: usize) -> i32;
}

/// Calls `fill(buffer, capacity)` until the answer fits, and returns it. `None` when `fill`
/// answers below 0.
pub fn fetch(mut fill: impl FnMut(*mut u8, usize) -> i32) -> Option<Vec<u8>> {
    let mut cap = 4096;
    loop {
        let mut buf = vec![0u8; cap];
        let n = fill(buf.as_mut_ptr(), cap);
        if n < 0 {
            return None;
        }
        let n = n as usize;
        if n <= cap {
            buf.truncate(n);
            return Some(buf);
        }
        cap = n;
    }
}

/// The page's message for the last failure.
pub fn error() -> io::Error {
    // SAFETY: the page writes at most `cap` bytes into the buffer.
    let text = fetch(|out, cap| unsafe { last_error(out, cap) })
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "the browser couldn't reach the device".to_string());
    io::Error::other(text)
}
