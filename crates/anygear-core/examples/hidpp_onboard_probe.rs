//! Read-only: dumps a Logitech mouse's onboard memory (HID++ feature 0x8100): the memory
//! description, the mode, the active profile, the profile directory and every profile sector
//! it lists, plus the factory (ROM) profiles, each with its checksum checked. Nothing is written.
//!
//! cargo run -p anygear-core --example hidpp_onboard_probe -- <vid> <pid> <device index hex>
//! The Superlight through its receiver: -- 046d c547 01
use anygear_core::hidpp::{Hidpp, COLLECTIONS};
use anygear_core::transport::{HidTransport, Transport};
use anygear_core::{group_devices, Discovery, HidDiscovery};

const ONBOARD: u16 = 0x8100;

/// CRC-CCITT (0x1021, starting at 0xFFFF), as the sectors end with.
fn crc(bytes: &[u8]) -> u16 {
    let mut c: u16 = 0xffff;
    for &b in bytes {
        c ^= u16::from(b) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 {
                (c << 1) ^ 0x1021
            } else {
                c << 1
            };
        }
    }
    c
}

fn read_sector<T: Transport>(dev: &mut Hidpp<T>, sector: u16, size: u16) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(usize::from(size));
    let mut offset = 0u16;
    while offset < size {
        // The last read starts 16 bytes before the end, so it never runs past the sector.
        let at = offset.min(size - 16);
        let [sh, sl] = sector.to_be_bytes();
        let [oh, ol] = at.to_be_bytes();
        match dev.call(ONBOARD, 5, &[sh, sl, oh, ol]) {
            Ok(r) => {
                let skip = usize::from(offset - at);
                out.extend_from_slice(&r[skip..16]);
            }
            Err(e) => {
                println!("  sector {sector:#06x}: read failed at {at:#x}: {e}");
                return None;
            }
        }
        offset = at + 16;
    }
    Some(out)
}

fn dump(name: &str, bytes: &[u8]) {
    let n = bytes.len();
    let stored = u16::from_be_bytes([bytes[n - 2], bytes[n - 1]]);
    let ok = crc(&bytes[..n - 2]) == stored;
    println!(
        "{name}: {n} bytes, checksum {}",
        if ok { "ok" } else { "DOESN'T MATCH" }
    );
    for (i, row) in bytes.chunks(16).enumerate() {
        if row.iter().all(|&b| b == 0xff) && i > 0 {
            continue;
        }
        let hex: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
        println!("  {:04x}: {}", i * 16, hex.join(" "));
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let vid = u16::from_str_radix(&a[1], 16).unwrap();
    let pid = u16::from_str_radix(&a[2], 16).unwrap();
    let index = u8::from_str_radix(&a[3], 16).unwrap();
    let devices = group_devices(&HidDiscovery.enumerate().unwrap());
    let d = devices
        .iter()
        .find(|d| d.vendor_id == vid && d.product_id == pid)
        .expect("device");
    let mut dev = Hidpp::new(HidTransport::open(d, &COLLECTIONS).unwrap(), index);

    let info = dev.call(ONBOARD, 0, &[]).expect("onboard description");
    println!("description: {:02x?}", &info[..16]);
    let sector_count = u16::from(info[6]);
    let sector_size = u16::from_be_bytes([info[7], info[8]]);
    println!(
        "  memory model {}, profile format {}, macro format {}, profiles {}, ROM profiles {}, buttons {}, sectors {}, sector size {}",
        info[0], info[1], info[2], info[3], info[4], info[5], sector_count, sector_size
    );
    let mode = dev.call(ONBOARD, 2, &[]).expect("mode")[0];
    println!(
        "mode: {mode} ({})",
        match mode {
            1 => "onboard",
            2 => "host",
            _ => "?",
        }
    );
    match dev.call(ONBOARD, 4, &[]) {
        Ok(r) => println!("current profile: {:02x?}", &r[..4]),
        Err(e) => println!("current profile: {e}"),
    }
    match dev.call(ONBOARD, 0x0b, &[]) {
        Ok(r) => println!("current DPI index: {:02x?}", &r[..4]),
        Err(e) => println!("current DPI index: {e}"),
    }

    let Some(directory) = read_sector(&mut dev, 0x0000, sector_size) else {
        return;
    };
    dump("directory (sector 0x0000)", &directory);
    let mut sectors = Vec::new();
    for entry in directory.chunks(4) {
        let sector = u16::from_be_bytes([entry[0], entry[1]]);
        if sector == 0xffff {
            break;
        }
        println!("  entry: sector {sector:#06x}, enabled {}", entry[2]);
        sectors.push(sector);
    }
    for s in sectors {
        if let Some(bytes) = read_sector(&mut dev, s, sector_size) {
            dump(&format!("profile sector {s:#06x}"), &bytes);
        }
    }
    for i in 0..=u16::from(info[4]).max(1) {
        let s = 0x0100 + i;
        if let Some(bytes) = read_sector(&mut dev, s, sector_size) {
            dump(&format!("ROM sector {s:#06x}"), &bytes);
        }
    }
}
