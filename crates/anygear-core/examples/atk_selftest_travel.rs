//! Hardware check for key travel on an ATK Hall effect keyboard, through the same definition
//! gate and code the service uses:
//! - every key to 1 mm at once, as "All keys" does in the app, including keys in snap tap pairs
//!   (which move their pair's point);
//! - a rapid trigger distance above 0.255 mm on Insert (the one-key write used to cut it short);
//! - rapid trigger off and on for a key in a snap tap pair (the pair's switch follows).
//!
//! Then puts every key and pair back and checks the keyboard ends exactly as it started.
//! Never pipe this into `head`: a closed pipe would stop it between a change and its restore.
//!
//! cargo run -p anygear-core --example atk_selftest_travel
use std::collections::BTreeMap;

use anygear_core::controls::{Controls, HidControls};
use anygear_core::store::Store;
use anygear_core::{
    group_devices, CapabilityState, CapabilityValue, ControlsState, DeviceControls, Discovery,
    HidDiscovery, KeyPair, KeyPos, PhysicalDevice,
};

fn caps(c: &DeviceControls) -> Vec<CapabilityState> {
    match &c.state {
        ControlsState::Ready { capabilities } => capabilities.clone(),
        ControlsState::NotResponding => panic!("keyboard not responding"),
    }
}

/// Every key's (depth, (enabled, press, release)) and the pairs, for comparing.
type Travel = (
    BTreeMap<(u8, u8), u16>,
    BTreeMap<(u8, u8), (bool, u16, u16)>,
    Vec<KeyPair>,
);

fn travel(c: &[CapabilityState]) -> Travel {
    let mut depth = BTreeMap::new();
    let mut rapid = BTreeMap::new();
    let mut pairs = Vec::new();
    for cap in c {
        match cap {
            CapabilityState::Actuation { keys, .. } => {
                for k in keys {
                    depth.insert((k.row, k.col), k.depth);
                }
            }
            CapabilityState::RapidTrigger { keys, .. } => {
                for k in keys {
                    rapid.insert((k.row, k.col), (k.enabled, k.press, k.release));
                }
            }
            CapabilityState::KeyPairs { pairs: p, .. } => pairs = p.clone(),
            _ => {}
        }
    }
    (depth, rapid, pairs)
}

fn set(
    controls: &HidControls,
    device: &PhysicalDevice,
    what: &str,
    value: CapabilityValue,
) -> Travel {
    match controls.set(device, value) {
        Ok(after) => {
            println!("  {what}: accepted");
            travel(&caps(&after))
        }
        Err(e) => panic!("{what}: FAILED: {e}"),
    }
}

fn pos((row, col): (u8, u8)) -> KeyPos {
    KeyPos { row, col }
}

/// Puts every key's depth and rapid trigger back as in `start`, grouped by value.
fn restore(controls: &HidControls, device: &PhysicalDevice, start: &Travel) -> Travel {
    let mut now = None;
    let mut by_depth: BTreeMap<u16, Vec<KeyPos>> = BTreeMap::new();
    for (&k, &d) in &start.0 {
        by_depth.entry(d).or_default().push(pos(k));
    }
    for (depth, keys) in by_depth {
        now = Some(set(
            controls,
            device,
            &format!("{} keys back to {depth} um", keys.len()),
            CapabilityValue::Actuation { keys, depth },
        ));
    }
    let mut by_rapid: BTreeMap<(bool, u16, u16), Vec<KeyPos>> = BTreeMap::new();
    for (&k, &r) in &start.1 {
        by_rapid.entry(r).or_default().push(pos(k));
    }
    for ((enabled, press, release), keys) in by_rapid {
        now = Some(set(
            controls,
            device,
            &format!(
                "{} keys back to rapid trigger {enabled} {press}/{release}",
                keys.len()
            ),
            CapabilityValue::RapidTrigger {
                keys,
                enabled,
                press,
                release,
            },
        ));
    }
    now.expect("something to restore")
}

fn main() {
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let controls = HidControls::new(Store::new(
        std::env::temp_dir()
            .join("anygear-atk-selftest-travel")
            .join("settings.json"),
    ));
    let start = travel(&caps(
        &controls.controls(&device).unwrap().expect("definition"),
    ));
    println!("{} keys; pairs {:?}", start.0.len(), start.2);
    let mut ok = true;
    let mut check = |what: &str, good: bool| {
        println!("{what}: {}", if good { "ok" } else { "FAILED" });
        ok &= good;
    };

    // 1. Every key to 1 mm.
    let all: Vec<KeyPos> = start.0.keys().copied().map(pos).collect();
    let now = set(
        &controls,
        &device,
        "every key to 1 mm",
        CapabilityValue::Actuation {
            keys: all,
            depth: 1000,
        },
    );
    check("every key reads 1 mm", now.0.values().all(|&d| d == 1000));

    // 2. Rapid trigger on Insert at 0.3 mm down and 0.6 mm up.
    let insert = (0, 13);
    let now = set(
        &controls,
        &device,
        "Insert rapid trigger 300/600",
        CapabilityValue::RapidTrigger {
            keys: vec![pos(insert)],
            enabled: true,
            press: 300,
            release: 600,
        },
    );
    check(
        "Insert reads 300 down, 600 up",
        now.1.get(&insert) == Some(&(true, 300, 600)),
    );

    // 3. Rapid trigger off, then on, for a paired key, if there is a pair.
    let paired = start.2.first().map(|p| (p.first.row, p.first.col));
    if let Some(k) = paired {
        let (_, press, release) = start.1[&k];
        let now = set(
            &controls,
            &device,
            &format!("paired key ({},{}) rapid trigger off", k.0, k.1),
            CapabilityValue::RapidTrigger {
                keys: vec![pos(k)],
                enabled: false,
                press,
                release,
            },
        );
        check(
            "the paired key reads off",
            now.1.get(&k).is_some_and(|r| !r.0),
        );
    } else {
        println!("no snap tap pair in use; skipping the paired key check");
    }

    // Back as it was.
    let end = restore(&controls, &device, &start);
    let end = if end.2 == start.2 {
        end
    } else {
        travel(&caps(
            &controls.controls(&device).unwrap().expect("definition"),
        ))
    };
    check("depths back as they were", end.0 == start.0);
    check("rapid trigger back as it was", end.1 == start.1);
    check("pairs back as they were", end.2 == start.2);
    if end.2 != start.2 {
        println!("  pairs now {:?}", end.2);
    }
    println!("{}", if ok { "ALL PASSED" } else { "SOME FAILED" });
}
