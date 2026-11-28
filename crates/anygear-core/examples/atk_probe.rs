//! Read-only probe of an ATK Hall effect keyboard (vendor 0x373B) on its configuration
//! interface (usage page 0xFF60, usage 0x61). Sends only "get" commands: protocol version,
//! firmware, travel limits, dead zone, feature flags, report rate, lighting, keymap, and each
//! key's actuation point and rapid trigger. Nothing here changes the keyboard.
//!
//! cargo run -p anygear-core --example atk_probe [product_id_hex]
use std::time::{Duration, Instant};

const VENDOR: u16 = 0x373b;

fn main() {
    let product = std::env::args()
        .nth(1)
        .map(|p| u16::from_str_radix(p.trim_start_matches("0x"), 16).expect("product id in hex"))
        .unwrap_or(0x1220);
    let api = hidapi::HidApi::new().unwrap();
    for d in api
        .device_list()
        .filter(|d| d.vendor_id() == VENDOR && d.product_id() == product)
    {
        println!(
            "interface {}  usage page {:04x}  usage {:04x}  {}",
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            d.product_string().unwrap_or("")
        );
    }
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

    // One request, one reply. Replies echo the command; 0x02 replies also echo byte 1, and
    // custom (0x96) replies the channel at byte 2.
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
            if payload[0] == 0x02 && payload.len() > 1 && buf[1] != payload[1] {
                continue;
            }
            if payload.len() > 2 && payload[1] == 0x96 && buf[2] != payload[2] {
                continue;
            }
            // Per-key replies echo the key, pair replies the slot: another program talking to
            // the keyboard at the same time must not be mistaken for our answer.
            if payload.len() > 4 && matches!(payload[2], 0x03 | 0x07) && buf[3..5] != payload[3..5]
            {
                continue;
            }
            if payload.len() > 6 && payload[2] == 0x20 && buf[6] != payload[6] {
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
    let u16be = |b: &[u8; 32], i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    let show = |label: &str, payload: &[u8]| -> Option<[u8; 32]> {
        let reply = ask(payload);
        match &reply {
            Some(r) => println!("{label:<22} {}", hex(&r[..16])),
            None => println!("{label:<22} no reply"),
        }
        reply
    };

    println!();
    show("protocol version", &[0x01]);
    if let Some(r) = show("firmware", &[0x02, 0x96]) {
        println!("{:<22} {:x}.{:02x}", "  -> version", r[5], r[6]);
    }
    if let Some(r) = show("travel limits", &[0x02, 0x96, 0x24]) {
        let mm = |i| f64::from(u16be(&r, i)) / 1000.0;
        println!(
            "  -> travel {}..{} step {}, rapid trigger {}..{} step {} (mm)",
            mm(5),
            mm(3),
            mm(7),
            mm(11),
            mm(9),
            mm(13)
        );
    }
    if let Some(r) = show("dead zone", &[0x02, 0x96, 0x0b]) {
        println!(
            "  -> top {} mm, bottom {} mm",
            f64::from(u16be(&r, 3)) / 1000.0,
            f64::from(u16be(&r, 5)) / 1000.0
        );
    }
    show("feature block", &[0x02, 0x96, 0x11]);
    show("bottom optimisation", &[0x02, 0x96, 0x1d]);
    show("game mode", &[0x02, 0x96, 0x1e]);
    show("ai match", &[0x02, 0x96, 0x25]);
    show("light-off timer", &[0x02, 0x96, 0x26]);
    show("report rate", &[0x02, 0x96, 0x46]);
    show("lighting", &[0x08, 0x41]);

    // Keymap: rows x cols big-endian keycodes, read 28 bytes at a time.
    let (rows, cols) = (6usize, 15usize);
    let mut keymap = Vec::new();
    let total = rows * cols * 2;
    let mut offset = 0;
    while offset < total {
        let len = 28.min(total - offset);
        match ask(&[0x12, (offset >> 8) as u8, offset as u8, len as u8]) {
            Some(r) => keymap.extend_from_slice(&r[4..4 + len]),
            None => {
                println!("keymap read failed at {offset}");
                break;
            }
        }
        offset += len;
    }
    if keymap.len() == total {
        println!("\nkeymap (layer 0, hex keycodes):");
        for row in 0..rows {
            let line: Vec<String> = (0..cols)
                .map(|c| {
                    let i = (row * cols + c) * 2;
                    format!("{:04x}", u16::from_be_bytes([keymap[i], keymap[i + 1]]))
                })
                .collect();
            println!("  {}", line.join(" "));
        }
    }

    println!("\nactuation point per key (mm), raw reply of the first key:");
    for row in 0..rows as u8 {
        let mut line = Vec::new();
        for col in 0..cols as u8 {
            match ask(&[0x02, 0x96, 0x03, row, col]) {
                Some(r) => {
                    if row == 0 && col == 0 {
                        println!("  raw {}", hex(&r[..12]));
                    }
                    line.push(format!("{:5.2}", f64::from(u16be(&r, 5)) / 1000.0));
                }
                None => line.push("  -  ".into()),
            }
        }
        println!("  {}", line.join(" "));
    }

    println!("\nrapid trigger per key (on, press/release mm), raw reply of the first key:");
    for row in 0..rows as u8 {
        let mut line = Vec::new();
        for col in 0..cols as u8 {
            match ask(&[0x02, 0x96, 0x07, row, col]) {
                Some(r) => {
                    if row == 0 && col == 0 {
                        println!("  raw {}", hex(&r[..12]));
                    }
                    line.push(format!(
                        "{}{:.2}/{:.2}",
                        if r[5] != 0 { "+" } else { "-" },
                        f64::from(u16be(&r, 8)) / 1000.0,
                        f64::from(u16be(&r, 6)) / 1000.0
                    ));
                }
                None => line.push("    -    ".into()),
            }
        }
        println!("  {}", line.join(" "));
    }

    println!("\nadvanced key slots (RS, SOCD, OKS, AKS):");
    for index in 0..20u8 {
        let mut payload = [0u8; 24];
        payload[0] = 0x02;
        payload[1] = 0x96;
        payload[2] = 0x20;
        payload[5] = 1; // read
        payload[6] = index;
        payload[8] = index;
        if let Some(r) = ask(&payload) {
            if r[7] != 0 {
                println!("  slot {index:2}: {}", hex(&r[..24]));
            }
        }
    }
    println!("(empty slots not shown)");
}
