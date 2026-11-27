//! Read-only HID++ 2.0 probe: asks a Logitech device which features it has. Sends only
//! Root.GetProtocolVersion and Root.GetFeature, which never change device state.
//! Usage: cargo run -p anygear-core --example hidpp_probe -- <vid hex> <pid hex>

use std::time::{Duration, Instant};

const LONG: u8 = 0x11;
const SWID: u8 = 0x0a;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let vid = u16::from_str_radix(args.get(1).map(String::as_str).unwrap_or("046d"), 16).unwrap();
    let pid = u16::from_str_radix(args.get(2).map(String::as_str).unwrap_or("c547"), 16).unwrap();
    let api = hidapi::HidApi::new().unwrap();
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == vid
                && d.product_id() == pid
                && d.usage_page() == 0xff00
                && d.usage() == 0x0002
        })
        .expect("no HID++ long-report interface found");
    let dev = info.open_device(&api).expect("open failed");
    // Short replies and errors arrive on the short-report collection on Windows; watch it too.
    let short = api
        .device_list()
        .find(|d| {
            d.vendor_id() == vid
                && d.product_id() == pid
                && d.usage_page() == 0xff00
                && d.usage() == 0x0001
        })
        .and_then(|d| d.open_device(&api).ok());
    if let Some(s) = &short {
        let mut b = [0u8; 20];
        let _ = s.set_blocking_mode(false);
        let _ = s.read(&mut b);
    }
    let watch = |label: &str| {
        if let Some(s) = &short {
            let mut b = [0u8; 20];
            while let Ok(n) = s.read_timeout(&mut b, 50) {
                if n == 0 {
                    break;
                }
                println!("  short rx after {label}: {:02x?}", &b[..n]);
            }
        }
    };

    for index in [0xffu8, 1, 2, 3, 4, 5, 6] {
        let reply = request(&dev, index, 0x00, 0x1, &[]);
        watch(&format!("ping 0x{index:02x}"));
        let Some(r) = reply else { continue };
        println!("device index 0x{index:02x}: HID++ {}.{}", r[4], r[5]);
        for (id, name) in [
            (0x0001u16, "feature set"),
            (0x0003, "firmware info"),
            (0x0005, "name and type"),
            (0x1000, "battery status"),
            (0x1001, "battery voltage"),
            (0x1004, "unified battery"),
            (0x2201, "adjustable DPI"),
            (0x8060, "report rate"),
            (0x8061, "extended report rate"),
            (0x8100, "onboard profiles"),
            (0x1b04, "special keys"),
            (0x8070, "colour LEDs"),
            (0x8123, "force feedback"),
        ] {
            if let Some(r) = request(&dev, index, 0x00, 0x0, &[(id >> 8) as u8, id as u8]) {
                if r[4] != 0 {
                    println!(
                        "  0x{id:04x} {name:<22} index {:>2}  version {}",
                        r[4], r[6]
                    );
                }
            }
        }
    }
}

/// Sends one long request and waits for the matching reply. Returns None on error or timeout.
fn request(
    dev: &hidapi::HidDevice,
    index: u8,
    feature: u8,
    function: u8,
    params: &[u8],
) -> Option<[u8; 20]> {
    let mut out = [0u8; 20];
    out[0] = LONG;
    out[1] = index;
    out[2] = feature;
    out[3] = (function << 4) | SWID;
    out[4..4 + params.len()].copy_from_slice(params);
    if let Err(e) = dev.write(&out) {
        if std::env::var_os("PROBE_DEBUG").is_some() {
            eprintln!("write to 0x{index:02x} failed: {e}");
        }
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(400);
    let mut buf = [0u8; 20];
    while Instant::now() < deadline {
        let n = dev.read_timeout(&mut buf, 100).ok()?;
        if std::env::var_os("PROBE_DEBUG").is_some() && n > 0 {
            eprintln!("  rx {:02x?}", &buf[..n.min(8)]);
        }
        if n < 4 || buf[1] != index {
            continue;
        }
        // Error reply: feature 0xFF echoing our feature/function.
        if buf[2] == 0xff && buf[3] == feature && buf[4] == out[3] {
            return None;
        }
        if buf[2] == feature && buf[3] == out[3] {
            return Some(buf);
        }
    }
    None
}
