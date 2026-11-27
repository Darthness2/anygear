//! Read-only Logitech receiver probe (HID++ 1.0 register reads only: 0x81 read short, 0x83 read long).
use std::time::{Duration, Instant};

fn main() {
    let api = hidapi::HidApi::new().unwrap();
    let find = |usage: u16| {
        api.device_list()
            .find(|d| {
                d.vendor_id() == 0x046d
                    && d.product_id() == 0xc547
                    && d.usage_page() == 0xff00
                    && d.usage() == usage
            })
            .and_then(|d| d.open_device(&api).ok())
    };
    let short = find(0x0001).expect("short collection");
    let long = find(0x0002).expect("long collection");
    let read_any = |label: &str| {
        let deadline = Instant::now() + Duration::from_millis(300);
        let mut b = [0u8; 20];
        while Instant::now() < deadline {
            for d in [&short, &long] {
                if let Ok(n) = d.read_timeout(&mut b, 30) {
                    if n > 0 && b[1] == 0xff {
                        println!("{label}: {:02x?}", &b[..n]);
                        return;
                    }
                }
            }
        }
        println!("{label}: no reply");
    };
    // 0x02: connection state (number of connected devices). 0xB5: pairing info per slot.
    let _ = short.write(&[0x10, 0xff, 0x81, 0x02, 0, 0, 0]);
    read_any("connection state  (reg 0x02)");
    let _ = short.write(&[0x10, 0xff, 0x81, 0xf1, 0x01, 0, 0]);
    read_any("firmware          (reg 0xF1/01)");
    for slot in 0..6u8 {
        let _ = short.write(&[0x10, 0xff, 0x83, 0xb5, 0x20 + slot, 0, 0]);
        read_any(&format!(
            "pairing slot {}    (reg 0xB5/{:02x})",
            slot + 1,
            0x20 + slot
        ));
    }
}
