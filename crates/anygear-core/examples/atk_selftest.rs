//! Hardware check for an ATK Hall effect keyboard, through the same definition gate the app
//! uses. Reads everything, makes small changes on the Insert key, the dead zones and one empty
//! pair slot, checks each was kept, puts every one back, and confirms the keyboard ends exactly
//! as it started.
//!
//! cargo run -p anygear-core --example atk_selftest
use std::time::Instant;

use anygear_core::controls::{Controls, HidControls};
use anygear_core::store::Store;
use anygear_core::{
    group_devices, CapabilityState, CapabilityValue, ControlsState, Discovery, HidDiscovery,
    KeyPair, KeyPos, PairMode,
};

fn caps(c: &anygear_core::DeviceControls) -> Vec<CapabilityState> {
    match &c.state {
        ControlsState::Ready { capabilities } => capabilities.clone(),
        ControlsState::NotResponding => panic!("keyboard not responding"),
    }
}

fn main() {
    let interfaces = HidDiscovery.enumerate().expect("list devices");
    let device = group_devices(&interfaces)
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let dir = std::env::temp_dir().join("anygear-atk-selftest");
    let controls = HidControls::new(Store::new(dir.join("settings.json")));

    let t = Instant::now();
    let before = controls
        .controls(&device)
        .unwrap()
        .expect("definition matches");
    println!("read everything in {} ms", t.elapsed().as_millis());
    let start = caps(&before);
    for cap in &start {
        match cap {
            CapabilityState::Actuation { keys, min, max } => {
                println!("actuation: {} keys, limits {min}..{max} um", keys.len())
            }
            CapabilityState::RapidTrigger { keys, min, max } => println!(
                "rapid trigger: on for {} keys, limits {min}..{max} um",
                keys.iter().filter(|k| k.enabled).count()
            ),
            CapabilityState::DeadZone { top, bottom, max } => {
                println!("dead zone: top {top} bottom {bottom} (max {max}) um")
            }
            CapabilityState::KeyPairs { pairs, slots } => {
                println!("pairs: {pairs:?} of {slots}")
            }
            _ => {}
        }
    }

    let insert = KeyPos { row: 0, col: 13 };
    let delete = KeyPos { row: 0, col: 14 };
    let depth = start
        .iter()
        .find_map(|c| match c {
            CapabilityState::Actuation { keys, .. } => keys
                .iter()
                .find(|k| (k.row, k.col) == (0, 13))
                .map(|k| k.depth),
            _ => None,
        })
        .expect("Insert key");
    let rapid = start
        .iter()
        .find_map(|c| match c {
            CapabilityState::RapidTrigger { keys, .. } => {
                keys.iter().find(|k| (k.row, k.col) == (0, 13)).copied()
            }
            _ => None,
        })
        .expect("Insert key");
    let (top, bottom) = start
        .iter()
        .find_map(|c| match c {
            CapabilityState::DeadZone { top, bottom, .. } => Some((*top, *bottom)),
            _ => None,
        })
        .unwrap();
    let free_slot = start
        .iter()
        .find_map(|c| match c {
            CapabilityState::KeyPairs { pairs, slots } => {
                (0..*slots).find(|s| pairs.iter().all(|p| p.slot != *s))
            }
            _ => None,
        })
        .expect("a free pair slot");

    let steps: Vec<(&str, CapabilityValue, CapabilityValue)> = vec![
        (
            "Insert actuation",
            CapabilityValue::Actuation {
                keys: vec![insert],
                depth: depth + 100,
            },
            CapabilityValue::Actuation {
                keys: vec![insert],
                depth,
            },
        ),
        (
            "Insert rapid trigger",
            CapabilityValue::RapidTrigger {
                keys: vec![insert],
                enabled: true,
                press: 100,
                release: 200,
            },
            CapabilityValue::RapidTrigger {
                keys: vec![insert],
                enabled: rapid.enabled,
                press: rapid.press,
                release: rapid.release,
            },
        ),
        (
            "dead zones",
            CapabilityValue::DeadZone {
                top: top + 100,
                bottom: bottom + 50,
            },
            CapabilityValue::DeadZone { top, bottom },
        ),
        (
            "pair Insert + Delete",
            CapabilityValue::KeyPair(KeyPair {
                slot: free_slot,
                first: insert,
                second: delete,
                mode: PairMode::LastPressed,
            }),
            CapabilityValue::ClearKeyPair(free_slot),
        ),
    ];

    for (name, change, restore) in steps {
        let t = Instant::now();
        let result = controls.set(&device, change.clone());
        let elapsed = t.elapsed().as_millis();
        match &result {
            Ok(_) => println!("set {name}: kept ({elapsed} ms including the full read back)"),
            Err(e) => println!("set {name}: FAILED: {e}"),
        }
        match controls.set(&device, restore) {
            Ok(_) => println!("  restored"),
            Err(e) => println!("  RESTORE FAILED: {e}"),
        }
    }

    let after = caps(&controls.controls(&device).unwrap().unwrap());
    if after == start {
        println!("keyboard is exactly as it started");
    } else {
        println!("DIFFERENCES after the test:");
        for (a, b) in start.iter().zip(after.iter()) {
            if a != b {
                println!("  before {a:?}\n  after  {b:?}");
            }
        }
    }
}
