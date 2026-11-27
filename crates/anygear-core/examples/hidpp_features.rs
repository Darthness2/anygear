//! Read-only: lists every HID++ 2.0 feature a device reports (Root + FeatureSet queries only).
//! Usage: cargo run -p anygear-core --example hidpp_features -- <vid> <pid> <device index hex>
use anygear_core::hidpp::{Hidpp, COLLECTIONS};
use anygear_core::transport::HidTransport;
use anygear_core::{group_devices, Discovery, HidDiscovery};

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
    match dev.call(0x0000, 1, &[0, 0, 0x5a]) {
        Ok(r) => println!("HID++ {}.{}", r[0], r[1]),
        Err(e) => {
            println!("no HID++ 2.0 answer: {e}");
            return;
        }
    }
    let count = dev.call(0x0001, 0, &[]).unwrap()[0];
    for i in 1..=count {
        let r = dev.call(0x0001, 1, &[i]).unwrap();
        println!(
            "  index {i:>2}: feature 0x{:02x}{:02x}  version {}",
            r[0], r[1], r[3]
        );
    }
}
