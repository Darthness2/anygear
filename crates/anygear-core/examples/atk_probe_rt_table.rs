//! Read-only: reads an ATK keyboard's rapid trigger table (channel 0x0E, four keys a message),
//! prints the raw replies of the first two messages, and compares every position with the
//! one-key read (channel 0x07). Nothing here changes the keyboard.
//!
//! cargo run -p anygear-core --example atk_probe_rt_table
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
        .expect("configuration interface");
    let ask = |payload: &[u8], echo: &[usize]| -> Option<[u8; 32]> {
        let mut frame = [0u8; 33];
        frame[1..1 + payload.len()].copy_from_slice(payload);
        dev.write(&frame).ok()?;
        let deadline = Instant::now() + Duration::from_millis(400);
        let mut buf = [0u8; 32];
        while Instant::now() < deadline {
            let n = dev.read_timeout(&mut buf, 50).ok()?;
            if n == 0 || buf[0] != payload[0] || buf[1] != payload[1] || buf[2] != payload[2] {
                continue;
            }
            if echo.iter().any(|&i| buf[i] != payload[i]) {
                continue;
            }
            return Some(buf);
        }
        None
    };
    let be = |b: &[u8], i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    let (rows, cols) = (6usize, 15usize);
    let total = rows * cols;
    let mut table = Vec::new();
    let mut start = 0;
    while start < total {
        let [hi, lo] = (start as u16).to_be_bytes();
        let Some(r) = ask(&[0x02, 0x96, 0x0e, 0, 0, hi, lo, 4], &[]) else {
            println!("no reply at {start}");
            return;
        };
        if start < 8 {
            println!(
                "raw at {start:2}: {}",
                r.iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        for e in r[8..28].chunks(5).take(total - start) {
            table.push((e[0] != 0, be(e, 3), be(e, 1)));
        }
        start += 4;
    }
    let mut differ = 0;
    for row in 0..rows {
        for col in 0..cols {
            let one = ask(&[0x02, 0x96, 0x07, row as u8, col as u8], &[3, 4])
                .map(|r| (r[5] != 0, be(&r, 8), be(&r, 6)));
            let t = table[row * cols + col];
            if one != Some(t) {
                differ += 1;
                println!("  ({row},{col}) table {t:?}, one-key {one:?}");
            }
        }
    }
    println!("{total} positions, {differ} differ between the table and one-key reads");
}
