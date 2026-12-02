//! Read-only look at a wheel's input: lists its HID collections, prints the report descriptor of
//! the joystick collection, and counts input reports over one second without touching anything.
//!
//! cargo run -p anygear-core --example wheel_probe [vid:pid hex, default 046d:c24f]
use std::time::{Duration, Instant};

fn main() {
    let (vid, pid) = std::env::args()
        .nth(1)
        .and_then(|a| {
            let (v, p) = a.split_once(':')?;
            Some((
                u16::from_str_radix(v, 16).ok()?,
                u16::from_str_radix(p, 16).ok()?,
            ))
        })
        .unwrap_or((0x046d, 0xc24f));
    let api = hidapi::HidApi::new().unwrap();
    for d in api
        .device_list()
        .filter(|d| d.vendor_id() == vid && d.product_id() == pid)
    {
        println!(
            "interface {} usage page {:04x} usage {:04x}",
            d.interface_number(),
            d.usage_page(),
            d.usage()
        );
    }
    let dev = api
        .device_list()
        .find(|d| {
            d.vendor_id() == vid
                && d.product_id() == pid
                && d.usage_page() == 1
                && matches!(d.usage(), 4 | 5)
        })
        .and_then(|d| d.open_device(&api).ok())
        .expect("joystick collection");
    let mut desc = [0u8; 4096];
    let n = dev.get_report_descriptor(&mut desc).expect("descriptor");
    println!("descriptor ({n} bytes):");
    for chunk in desc[..n].chunks(24) {
        println!(
            "  {}",
            chunk
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    let start = Instant::now();
    let mut count = 0;
    let mut last = Vec::new();
    let mut buf = [0u8; 64];
    while start.elapsed() < Duration::from_secs(1) {
        if let Ok(n) = dev.read_timeout(&mut buf, 50) {
            if n > 0 {
                count += 1;
                last = buf[..n].to_vec();
            }
        }
    }
    println!(
        "{count} reports in 1 s; last: {}",
        last.iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    // Ask for the current input report directly (a read, over the control endpoint).
    for _ in 0..3 {
        let mut report = [0u8; 13];
        match dev.get_input_report(&mut report) {
            Ok(n) => println!(
                "get_input_report: {} bytes: {}",
                n,
                report[..n]
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Err(e) => println!("get_input_report failed: {e}"),
        }
    }
}
