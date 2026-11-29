//! Read-only probe of an ATK keyboard's tap-dance (mod-tap, toggle) and DKS tables. Prints the
//! raw first reply to each request, since Vial-style replies don't echo the command.
//! Requests used: FE 0D 00 (number of entries), FE 0D 01 n (read entry n), and
//! 02 96 0F 00 00 01 n (read DKS n). All are reads.
//!
//! cargo run -p anygear-core --example atk_probe_entries [index ...]
use std::time::{Duration, Instant};

fn main() {
    let extra: Vec<u8> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("index"))
        .collect();
    let api = hidapi::HidApi::new().unwrap();
    let dev = api
        .device_list()
        .find(|d| {
            d.vendor_id() == 0x373b
                && d.product_id() == 0x1220
                && d.usage_page() == 0xff60
                && d.usage() == 0x61
        })
        .and_then(|d| d.open_device(&api).ok())
        .expect("RS7 Air configuration interface");
    let hex = |b: &[u8]| {
        b.iter()
            .map(|x| format!("{x:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let raw = |label: String, payload: &[u8]| {
        // Drop anything already waiting.
        let mut buf = [0u8; 32];
        while dev.read_timeout(&mut buf, 5).unwrap_or(0) > 0 {}
        let mut frame = [0u8; 33];
        frame[1..1 + payload.len()].copy_from_slice(payload);
        dev.write(&frame).expect("write");
        let deadline = Instant::now() + Duration::from_millis(300);
        while Instant::now() < deadline {
            let n = dev.read_timeout(&mut buf, 50).unwrap_or(0);
            if n > 0 {
                println!("{label:<26} {}", hex(&buf[..28]));
                return;
            }
        }
        println!("{label:<26} no reply");
    };

    raw("entries (FE 0D 00)".into(), &[0xfe, 0x0d, 0x00]);
    let mut indexes = vec![0u8, 1, 2, 19, 20, 21, 32, 39, 40, 89];
    indexes.extend(extra);
    for i in &indexes {
        raw(
            format!("tap dance {i:>3} (FE 0D 01)"),
            &[0xfe, 0x0d, 0x01, *i],
        );
    }
    for i in &indexes {
        raw(
            format!("dks {i:>3} (02 96 0F ..)"),
            &[0x02, 0x96, 0x0f, 0, 0, 1, *i],
        );
    }
}
