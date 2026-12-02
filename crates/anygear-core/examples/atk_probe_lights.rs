//! Read-only probe of an ATK keyboard's lighting and settings: main lighting (08 41), logo and
//! side lights (02 96 21 / 27), per-key colours (08 45 row col 8), the feature block, the
//! anti-accidental, AI Match, sleep, polling-rate and auto-restart values. All are reads.
//!
//! cargo run -p anygear-core --example atk_probe_lights
use std::time::{Duration, Instant};

fn main() {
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
    // Waits for the reply whose first bytes match `echo`.
    let ask = |label: &str, payload: &[u8], echo: usize| {
        let mut buf = [0u8; 32];
        while dev.read_timeout(&mut buf, 5).unwrap_or(0) > 0 {}
        let mut frame = [0u8; 33];
        frame[1..1 + payload.len()].copy_from_slice(payload);
        dev.write(&frame).expect("write");
        let deadline = Instant::now() + Duration::from_millis(400);
        while Instant::now() < deadline {
            let n = dev.read_timeout(&mut buf, 50).unwrap_or(0);
            if n > 0 && buf[..echo] == payload[..echo] {
                println!("{label:<22} {}", hex(&buf[..30]));
                return;
            }
        }
        println!("{label:<22} no reply");
    };

    ask("lighting", &[0x08, 0x41], 2);
    ask("logo light", &[0x02, 0x96, 0x21], 3);
    ask("side light", &[0x02, 0x96, 0x27], 3);
    ask("feature", &[0x02, 0x96, 0x11], 3);
    ask("anti-accidental 1d", &[0x02, 0x96, 0x1d], 3);
    ask("performance 1e", &[0x02, 0x96, 0x1e], 3);
    ask("ai match 25", &[0x02, 0x96, 0x25], 3);
    ask("sleep 26", &[0x02, 0x96, 0x26], 3);
    ask("polling 46", &[0x02, 0x96, 0x46], 3);
    ask("auto restart 4e", &[0x02, 0x96, 0x4e], 3);
    for row in 0..6u8 {
        for col in [0u8, 8] {
            ask(
                &format!("key colours r{row} c{col}"),
                &[0x08, 0x45, row, col, 8],
                4,
            );
        }
    }
}
