//! AnyGear in the browser.
//!
//! The same device code as the background service, built as WebAssembly for the website. The
//! page (`src/web/app/bridge.ts`) reaches devices through WebHID, keeps profiles in the
//! browser's local storage, and sends one request at a time to [`handle`], in the same JSON
//! shape the desktop app sends the service. Nothing here leaves the browser.
//!
//! The rules are the service's: only devices with a bundled definition are written to, and only
//! with values their definition allows (`anygear_core::service` and `controls`).

use std::sync::{Mutex, OnceLock};

use anygear_core::definitions;
use anygear_core::profiles::Profiles;
use anygear_core::remembering::Remembering;
use anygear_core::service::{Failure, Service, INVALID_PARAMS};
use anygear_core::store::Store;
use anygear_core::{HidControls, HidDiscovery};
use serde_json::{json, Value};

/// What lives for as long as the page: the device code and the profiles.
struct State {
    controls: Remembering<HidControls>,
    profiles: Profiles,
    lock: Mutex<()>,
}

fn state() -> &'static State {
    static STATE: OnceLock<State> = OnceLock::new();
    STATE.get_or_init(|| State {
        // The same file names as on a computer; in the browser they are storage keys.
        controls: Remembering::new(
            HidControls::new(Store::new("settings.json")).with_profiles(Profiles::new("profiles")),
        ),
        profiles: Profiles::new("profiles"),
        lock: Mutex::new(()),
    })
}

/// The receivers a maker's wireless devices are found behind.
fn receivers(vendor_id: u16) -> &'static [u16] {
    if vendor_id == anygear_core::corsair::VENDOR {
        &anygear_core::corsair::RECEIVERS
    } else {
        &anygear_core::hidpp::RECEIVERS
    }
}

/// The devices the browser should offer when someone adds one: every wired device with a
/// definition, and Logitech and Corsair receivers (wireless devices are found behind them).
/// Receivers are listed by product ID: a filter on Logitech's HID++ collection alone also
/// offered every Logitech mouse plugged in by cable, supported or not.
pub fn device_filters() -> Value {
    let mut filters: Vec<Value> = Vec::new();
    for def in definitions::all() {
        for m in &def.matches {
            let behind = if m.wireless_id.is_some() {
                receivers(m.vendor_id)
            } else {
                &[]
            };
            for product in m.product_id.iter().chain(behind) {
                let filter = json!({ "vendorId": m.vendor_id, "productId": product });
                if !filters.contains(&filter) {
                    filters.push(filter);
                }
            }
        }
    }
    Value::Array(filters)
}

fn answer(method: &str, params: Value) -> Result<Value, Failure> {
    match method {
        "service.status" => Ok(json!({ "version": env!("CARGO_PKG_VERSION") })),
        "definitions.filters" => Ok(device_filters()),
        _ => {
            let s = state();
            Service {
                discovery: &HidDiscovery,
                controls: &s.controls,
                profiles: &s.profiles,
                device_lock: &s.lock,
            }
            .call(method, params)
        }
    }
}

/// Answers one request, `{"method": ..., "params": ...}`, with `{"result": ...}` or
/// `{"error": {"code": ..., "message": ...}}`.
pub fn handle(request: &str) -> String {
    let reply = match serde_json::from_str::<Value>(request) {
        Ok(Value::Object(mut r)) => {
            let method = r
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let params = r.remove("params").unwrap_or(Value::Null);
            answer(&method, params)
        }
        _ => Err((INVALID_PARAMS, "expected a request".to_string())),
    };
    match reply {
        Ok(result) => json!({ "result": result }),
        Err((code, message)) => json!({ "error": { "code": code, "message": message } }),
    }
    .to_string()
}

/// What the page calls. One request at a time: the page waits for each answer before it sends
/// the next, so the result buffer is never shared.
#[cfg(target_arch = "wasm32")]
mod exports {
    use std::sync::{Mutex, Once};

    static RESULT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    #[link(wasm_import_module = "anygear")]
    extern "C" {
        /// Shows why the module stopped, in the page's console.
        fn panicked(text: *const u8, len: usize);
    }

    /// The page only sees that the module stopped; this tells it why first.
    fn report_panics() {
        static HOOK: Once = Once::new();
        HOOK.call_once(|| {
            std::panic::set_hook(Box::new(|info| {
                let text = info.to_string();
                // SAFETY: the buffer is valid for its length for the duration of the call.
                unsafe { panicked(text.as_ptr(), text.len()) };
            }));
        });
    }

    /// Room for a request of `len` bytes, for the page to fill.
    #[no_mangle]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        let mut buf = Vec::<u8>::with_capacity(len.max(1));
        let ptr = buf.as_mut_ptr();
        std::mem::forget(buf);
        ptr
    }

    /// Gives back room from [`alloc`].
    ///
    /// # Safety
    /// `ptr` and `len` must come from one call to [`alloc`], given back once.
    #[no_mangle]
    pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
        drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
    }

    /// Answers the request in `ptr..ptr+len` and returns the answer's length; the answer is at
    /// [`result_ptr`] until the next call.
    ///
    /// # Safety
    /// `ptr` must point to `len` bytes the page wrote.
    #[no_mangle]
    pub unsafe extern "C" fn call(ptr: *const u8, len: usize) -> usize {
        report_panics();
        let request = std::slice::from_raw_parts(ptr, len);
        let answer = super::handle(&String::from_utf8_lossy(request)).into_bytes();
        let mut out = RESULT.lock().unwrap_or_else(|e| e.into_inner());
        *out = answer;
        out.len()
    }

    #[no_mangle]
    pub extern "C" fn result_ptr() -> *const u8 {
        RESULT.lock().unwrap_or_else(|e| e.into_inner()).as_ptr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_every_defined_device_and_logitech_receivers() {
        let filters = device_filters();
        let has = |f: Value| filters.as_array().unwrap().contains(&f);
        assert!(has(json!({ "vendorId": 0x373b, "productId": 0x1220 })));
        assert!(has(json!({ "vendorId": 0x046d, "productId": 0xc24f })));
        // Lightspeed and Bolt receivers, but not every Logitech device with HID++.
        assert!(has(json!({ "vendorId": 0x046d, "productId": 0xc547 })));
        assert!(has(json!({ "vendorId": 0x046d, "productId": 0xc548 })));
        assert!(!has(json!({ "vendorId": 0x046d, "usagePage": 0xff00 })));
        // A Logitech product ID with no definition isn't offered just for having HID++.
        assert!(!has(json!({ "vendorId": 0x046d, "productId": 0xc0ff })));
        // The Superlight 2 by cable has a definition, so it is.
        assert!(has(json!({ "vendorId": 0x046d, "productId": 0xc09b })));
        // A VIA keyboard (Keychron Q1).
        assert!(has(json!({ "vendorId": 0x3434, "productId": 0x0100 })));
        // The Ironclaw RGB Wireless by cable, and Corsair's receivers.
        assert!(has(json!({ "vendorId": 0x1b1c, "productId": 0x1b4c })));
        assert!(has(json!({ "vendorId": 0x1b1c, "productId": 0x1b66 })));
        assert!(!has(json!({ "vendorId": 0x1b1c, "productId": 0xc547 })));
        // A Razer mouse.
        assert!(has(json!({ "vendorId": 0x1532, "productId": 0x00b7 })));
    }

    #[test]
    fn answers_status_and_refuses_bad_requests() {
        let status: Value =
            serde_json::from_str(&handle(r#"{"method":"service.status"}"#)).unwrap();
        assert_eq!(status["result"]["version"], env!("CARGO_PKG_VERSION"));
        let bad: Value = serde_json::from_str(&handle("not json")).unwrap();
        assert_eq!(bad["error"]["code"], INVALID_PARAMS);
        let unknown: Value =
            serde_json::from_str(&handle(r#"{"method":"device.flash","params":{}}"#)).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
    }
}
