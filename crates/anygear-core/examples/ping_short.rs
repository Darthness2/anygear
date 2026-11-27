//! Read-only: HID++ 2.0 ping (Root.GetProtocolVersion) to device index 1 using a short report.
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
    let short = find(0x0001).unwrap();
    let long = find(0x0002).unwrap();
    for attempt in 1..=3 {
        let _ = short.write(&[0x10, 0x01, 0x00, 0x1a, 0x00, 0x00, 0x5a]);
        let deadline = Instant::now() + Duration::from_millis(800);
        let mut b = [0u8; 20];
        let mut got = false;
        while Instant::now() < deadline && !got {
            for d in [&short, &long] {
                if let Ok(n) = d.read_timeout(&mut b, 30) {
                    if n > 0 && b[1] == 0x01 {
                        println!("attempt {attempt}: {:02x?}", &b[..n]);
                        got = true;
                        break;
                    }
                }
            }
        }
        if !got {
            println!("attempt {attempt}: no reply");
        }
    }
}
