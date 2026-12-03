//! Diagnoses changing every key's actuation point at once, as "All keys" does in the app: sets
//! each key to a depth one after another, reads each back (again after a pause if it differs),
//! reports every key the keyboard didn't keep, then puts every key back as it was and checks the
//! keyboard ends exactly as it started. Never pipe this into `head`.
//!
//! cargo run -p anygear-core --example atk_depth_all [micrometres, default 1000]
use std::time::{Duration, Instant};

use anygear_core::atk::{self, Atk};
use anygear_core::transport::HidTransport;
use anygear_core::{
    group_devices, CapabilityState, Controls, ControlsState, Discovery, HidControls, HidDiscovery,
    KeyPos,
};

fn main() {
    let depth: u16 = std::env::args()
        .nth(1)
        .map(|a| a.parse().expect("micrometres"))
        .unwrap_or(1000);
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let controls = HidControls::new(anygear_core::store::Store::new(
        std::env::temp_dir()
            .join("anygear-atk-depth-all")
            .join("settings.json"),
    ));
    let state = controls.controls(&device).unwrap().expect("definition");
    let ControlsState::Ready { capabilities } = state.state else {
        panic!("keyboard not responding")
    };
    let keys: Vec<(KeyPos, u16)> = capabilities
        .iter()
        .find_map(|c| match c {
            CapabilityState::Actuation { keys, .. } => Some(
                keys.iter()
                    .map(|k| {
                        (
                            KeyPos {
                                row: k.row,
                                col: k.col,
                            },
                            k.depth,
                        )
                    })
                    .collect(),
            ),
            _ => None,
        })
        .expect("actuation");
    println!("{} keys; setting each to {depth} um", keys.len());

    let a = Atk::new(HidTransport::open(&device, &atk::COLLECTION).expect("open keyboard"));
    let t = Instant::now();
    let mut refused = Vec::new();
    for &(k, _) in &keys {
        if let Err(e) = a.set_depth(k, depth) {
            println!("  ({},{}) set failed: {e}", k.row, k.col);
            refused.push(k);
            continue;
        }
        let first = a.depth(k);
        if !matches!(first, Ok(d) if d == depth) {
            std::thread::sleep(Duration::from_millis(100));
            let later = a.depth(k);
            println!(
                "  ({},{}) read back {:?}, then {:?} after 100 ms",
                k.row, k.col, first, later
            );
            refused.push(k);
        }
    }
    println!(
        "{} of {} keys kept {depth} um, in {} ms",
        keys.len() - refused.len(),
        keys.len(),
        t.elapsed().as_millis()
    );

    // Put every key back, trying each up to three times.
    let mut ok = true;
    for &(k, was) in &keys {
        let mut back = false;
        for _ in 0..3 {
            if a.set_depth(k, was).is_ok() && matches!(a.depth(k), Ok(d) if d == was) {
                back = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if !back {
            println!("  ({},{}) NOT RESTORED to {was} um", k.row, k.col);
            ok = false;
        }
    }
    println!(
        "{}",
        if ok {
            "every key is back as it was"
        } else {
            "SOME KEYS WERE NOT RESTORED"
        }
    );
}
