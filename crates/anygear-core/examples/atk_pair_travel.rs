//! Diagnoses how a snap tap pair's own actuation point and rapid trigger relate to the two keys'
//! per-key settings. Uses the first pair slot in use: moves the pair's point, reads both keys,
//! tries a per-key rapid trigger change on the first key, then puts the pair and the key back
//! exactly as they were. Never pipe this into `head`.
//!
//! cargo run -p anygear-core --example atk_pair_travel
use std::time::Duration;

use anygear_core::atk::{self, Atk};
use anygear_core::transport::HidTransport;
use anygear_core::{group_devices, Discovery, HidDiscovery};

fn main() {
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let a = Atk::new(HidTransport::open(&device, &atk::COLLECTION).expect("open keyboard"));
    let (slot, pair) = (0..20u8)
        .find_map(|s| a.pair(s).ok().filter(|p| p.mode != 0).map(|p| (s, p)))
        .expect("a pair in use");
    let (k1, k2) = (pair.first, pair.second);
    println!("slot {slot}: {pair:?}");
    let show = |when: &str| {
        println!(
            "{when}: depth {:?} / {:?}, rapid {:?} / {:?}",
            a.depth(k1),
            a.depth(k2),
            a.rapid(k1),
            a.rapid(k2)
        );
    };
    show("as it is");

    let moved = atk::RawPair {
        point: 1000,
        ..pair
    };
    a.set_pair(slot, &moved).expect("pair written");
    std::thread::sleep(Duration::from_millis(50));
    println!("pair now {:?}", a.pair(slot));
    show("pair point 1000");

    let rapid_was = a.rapid(k1).expect("rapid read");
    let _ = a.set_rapid(k1, true, 300, 300);
    println!("first key rapid (on, 300, 300) -> {:?}", a.rapid(k1));
    let _ = a.set_rapid(k1, false, rapid_was.1, rapid_was.2);
    println!("first key rapid off -> {:?}", a.rapid(k1));
    let off = atk::RawPair {
        rapid: !pair.rapid,
        ..moved
    };
    a.set_pair(slot, &off).expect("pair written");
    println!("pair rapid flipped -> pair {:?}", a.pair(slot));
    show("pair rapid flipped");

    // Back as it was.
    let _ = a.set_rapid(k1, rapid_was.0, rapid_was.1, rapid_was.2);
    a.set_pair(slot, &pair).expect("pair restored");
    std::thread::sleep(Duration::from_millis(50));
    let back = a.pair(slot).expect("pair read");
    show("restored");
    let rapid_back = a.rapid(k1).expect("rapid read");
    println!(
        "{}",
        if back == pair && rapid_back == rapid_was {
            "pair and key are back as they were"
        } else {
            "NOT RESTORED"
        }
    );
}
