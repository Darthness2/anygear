//! Read-only probe of an ATK Hall effect keyboard's layers: VIA's layer count (0x11) and every
//! layer's keymap through the keymap buffer (0x12). Nothing here changes the keyboard.
//!
//! cargo run -p anygear-core --example atk_probe_layers [product_id_hex]
use std::time::{Duration, Instant};

const VENDOR: u16 = 0x373b;

fn main() {
    let product = std::env::args()
        .nth(1)
        .map(|p| u16::from_str_radix(p.trim_start_matches("0x"), 16).expect("product id in hex"))
        .unwrap_or(0x1220);
    let api = hidapi::HidApi::new().unwrap();
    let dev = api
        .device_list()
        .find(|d| {
            d.vendor_id() == VENDOR
                && d.product_id() == product
                && d.usage_page() == 0xff60
                && d.usage() == 0x61
        })
        .and_then(|d| d.open_device(&api).ok())
        .expect("configuration interface (0xFF60/0x61)");

    let ask = |payload: &[u8]| -> Option<[u8; 32]> {
        let mut frame = [0u8; 33];
        frame[1..1 + payload.len()].copy_from_slice(payload);
        dev.write(&frame).ok()?;
        let deadline = Instant::now() + Duration::from_millis(400);
        let mut buf = [0u8; 32];
        while Instant::now() < deadline {
            let n = dev.read_timeout(&mut buf, 50).ok()?;
            if n == 0 || buf[0] != payload[0] {
                continue;
            }
            if payload[0] == 0x12 && buf[1..3] != payload[1..3] {
                continue;
            }
            return Some(buf);
        }
        None
    };
    let hex = |b: &[u8]| {
        b.iter()
            .map(|x| format!("{x:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    };

    let count = ask(&[0x11]);
    match &count {
        Some(r) => println!("layer count reply  {}", hex(&r[..8])),
        None => println!("layer count: no reply"),
    }
    let reported = count.map(|r| r[1] as usize).filter(|&n| n > 0 && n <= 16);
    let layers = reported.unwrap_or(4);
    println!("reading {layers} layers\n");

    let (rows, cols) = (6usize, 15usize);
    let per_layer = rows * cols * 2;
    let mut specials = std::collections::BTreeMap::<u16, Vec<String>>::new();
    for layer in 0..layers {
        let mut map = Vec::new();
        let mut offset = layer * per_layer;
        let end = offset + per_layer;
        while offset < end {
            let len = 28.min(end - offset);
            match ask(&[0x12, (offset >> 8) as u8, offset as u8, len as u8]) {
                Some(r) => map.extend_from_slice(&r[4..4 + len]),
                None => {
                    println!("layer {layer}: read failed at {offset}");
                    break;
                }
            }
            offset += len;
        }
        if map.len() != per_layer {
            continue;
        }
        println!("layer {layer}:");
        for row in 0..rows {
            let line: Vec<String> = (0..cols)
                .map(|c| {
                    let i = (row * cols + c) * 2;
                    let code = u16::from_be_bytes([map[i], map[i + 1]]);
                    if code > 0xff {
                        specials
                            .entry(code)
                            .or_default()
                            .push(format!("L{layer} {row}:{c}"));
                    }
                    format!("{code:04x}")
                })
                .collect();
            println!("  {}", line.join(" "));
        }
    }
    println!("\ncodes above 0xFF:");
    for (code, at) in specials {
        println!("  {code:04x}  {}", at.join(", "));
    }
    // Spot check a key on each layer with VIA get-keycode, to confirm the layer byte works.
    println!("\nget-keycode (0x04) at 0:1 per layer:");
    for layer in 0..layers as u8 {
        match ask(&[0x04, layer, 0, 1]) {
            Some(r) => println!("  layer {layer}: {}", hex(&r[..6])),
            None => println!("  layer {layer}: no reply"),
        }
    }
}
