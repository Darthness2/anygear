//! Checks per-key rapid trigger distances across the whole range on the Insert key (not in any
//! pair): writes a few press and release distances, reads each back, then puts the key back
//! exactly as it was. Never pipe this into `head`.
//!
//! cargo run -p anygear-core --example atk_rapid_check
use anygear_core::atk::{self, Atk};
use anygear_core::transport::HidTransport;
use anygear_core::{group_devices, Discovery, HidDiscovery, KeyPos};

fn main() {
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let a = Atk::new(HidTransport::open(&device, &atk::COLLECTION).expect("open keyboard"));
    let insert = KeyPos { row: 0, col: 13 };
    let was = a.rapid(insert).expect("read");
    println!("Insert as it is: {was:?}");
    let mut ok = true;
    for (press, release) in [(100, 200), (255, 256), (300, 600), (1000, 1000), (3300, 1)] {
        let _ = a.set_rapid(insert, true, press, release);
        let back = a.rapid(insert);
        let kept = matches!(back, Ok((true, p, r)) if p == press && r == release);
        ok &= kept;
        println!(
            "  press {press} release {release} -> {back:?}{}",
            if kept { "" } else { "  DIFFERENT" }
        );
    }
    let _ = a.set_rapid(insert, was.0, was.1, was.2);
    let back = a.rapid(insert);
    println!("restored: {back:?}");
    println!(
        "{}",
        match (ok, matches!(back, Ok(b) if b == was)) {
            (true, true) => "every distance kept; Insert is back as it was",
            (false, true) => "SOME DISTANCES DIFFERED; Insert is back as it was",
            (_, false) => "INSERT NOT RESTORED",
        }
    );
}
