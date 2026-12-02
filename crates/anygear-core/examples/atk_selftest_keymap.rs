//! Hardware check of key remapping and profiles on an ATK RS7 Air, through the definition gate
//! and the same calls the service makes. Every change is read back from the keyboard, put back,
//! and the keyboard must end exactly as it started.
//!
//! 1. Insert on the first layer becomes F13, then Insert again.
//! 2. Three empty keys on the Windows Fn layer become F13, F14, F15 in one change, then empty.
//! 3. Codes the gate must refuse (bootloader, a mod-tap code, a layer that doesn't exist) are
//!    refused before anything is sent.
//! 4. A profile is saved, two settings are changed (Insert's actuation point and what it types),
//!    and applying the profile puts back exactly those two.
//!
//! Profiles and the "Original" snapshot go to a temporary folder, never the real ones.
//! Never pipe this into `head`: a closed pipe would stop it between a change and its restore.
//!
//! cargo run -p anygear-core --example atk_selftest_keymap
use anygear_core::capability::{KeyCode, KeyLayer};
use anygear_core::controls::{Controls, HidControls};
use anygear_core::profiles::{self, Profile, Profiles};
use anygear_core::store::{device_key, Store};
use anygear_core::{
    group_devices, CapabilityState, CapabilityValue, ControlsState, Discovery, HidDiscovery, KeyPos,
};

const INSERT: KeyPos = KeyPos { row: 0, col: 13 };
const F13: u16 = 0x68;
const TRANSPARENT: u16 = 0x0001;

fn caps(c: anygear_core::DeviceControls) -> Vec<CapabilityState> {
    match c.state {
        ControlsState::Ready { capabilities } => capabilities,
        ControlsState::NotResponding => panic!("keyboard not responding"),
    }
}

fn layers(caps: &[CapabilityState]) -> Vec<KeyLayer> {
    caps.iter()
        .find_map(|c| match c {
            CapabilityState::KeyMap { layers, .. } => Some(layers.clone()),
            _ => None,
        })
        .expect("the definition lists key_map")
}

fn code(caps: &[CapabilityState], layer: usize, k: KeyPos) -> u16 {
    layers(caps)[layer]
        .keys
        .iter()
        .find(|x| (x.row, x.col) == (k.row, k.col))
        .map(|x| x.code)
        .expect("key on the layer")
}

fn depth(caps: &[CapabilityState], k: KeyPos) -> u16 {
    caps.iter()
        .find_map(|c| match c {
            CapabilityState::Actuation { keys, .. } => keys
                .iter()
                .find(|x| (x.row, x.col) == (k.row, k.col))
                .map(|x| x.depth),
            _ => None,
        })
        .expect("actuation for the key")
}

fn remap(layer: u8, keys: &[(KeyPos, u16)]) -> CapabilityValue {
    CapabilityValue::KeyMap {
        layer,
        keys: keys
            .iter()
            .map(|(k, code)| KeyCode {
                row: k.row,
                col: k.col,
                code: *code,
            })
            .collect(),
    }
}

fn main() {
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let scratch = std::env::temp_dir().join("anygear-atk-keymap");
    let _ = std::fs::remove_dir_all(&scratch);
    let profiles_dir = scratch.join("profiles");
    let controls = HidControls::new(Store::new(scratch.join("settings.json")))
        .with_profiles(Profiles::new(&profiles_dir));
    let profiles = Profiles::new(&profiles_dir);
    let key = device_key(device.vendor_id, device.product_id);

    let start = caps(controls.controls(&device).unwrap().unwrap());
    let names: Vec<String> = layers(&start).iter().map(|l| l.name.clone()).collect();
    println!("layers: {}", names.join(", "));
    let insert_was = code(&start, 0, INSERT);
    println!("Insert on {}: {insert_was:#06x}", names[0]);

    // 1. One key on the first layer.
    match controls.set(&device, remap(0, &[(INSERT, F13)])) {
        Ok(after) => println!(
            "1. Insert -> F13: reads back {:#06x}",
            code(&caps(after), 0, INSERT)
        ),
        Err(e) => println!("1. Insert -> F13: FAILED: {e}"),
    }
    println!(
        "   Original kept before the first change: {}",
        profiles.original(&key).is_some()
    );
    match controls.set(&device, remap(0, &[(INSERT, insert_was)])) {
        Ok(after) => println!("   back: reads {:#06x}", code(&caps(after), 0, INSERT)),
        Err(e) => println!("   RESTORE FAILED: {e}"),
    }

    // 2. Three empty keys on the Fn layer, in one change.
    let empty: Vec<KeyPos> = layers(&start)[1]
        .keys
        .iter()
        .filter(|k| k.code == TRANSPARENT)
        .take(3)
        .map(|k| KeyPos {
            row: k.row,
            col: k.col,
        })
        .collect();
    let to: Vec<(KeyPos, u16)> = empty
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, F13 + i as u16))
        .collect();
    match controls.set(&device, remap(1, &to)) {
        Ok(after) => {
            let after = caps(after);
            let read: Vec<String> = empty
                .iter()
                .map(|k| format!("{}:{}={:#06x}", k.row, k.col, code(&after, 1, *k)))
                .collect();
            println!(
                "2. {} keys on {}: {}",
                empty.len(),
                names[1],
                read.join(" ")
            );
        }
        Err(e) => println!("2. {}: FAILED: {e}", names[1]),
    }
    let back: Vec<(KeyPos, u16)> = empty.iter().map(|k| (*k, TRANSPARENT)).collect();
    match controls.set(&device, remap(1, &back)) {
        Ok(after) => {
            let after = caps(after);
            let ok = empty.iter().all(|k| code(&after, 1, *k) == TRANSPARENT);
            println!("   back to empty: {ok}");
        }
        Err(e) => println!("   RESTORE FAILED: {e}"),
    }

    // 3. Refused by the gate before anything is sent.
    for (what, value) in [
        ("bootloader (QK_BOOT)", remap(0, &[(INSERT, 0x7c00)])),
        ("a mod-tap code", remap(0, &[(INSERT, 0x5700)])),
        (
            "hold for a layer that doesn't exist",
            remap(0, &[(INSERT, 0x5225)]),
        ),
        (
            "transparent on the first layer",
            remap(0, &[(INSERT, TRANSPARENT)]),
        ),
        ("a layer that doesn't exist", remap(7, &[(INSERT, F13)])),
    ] {
        match controls.set(&device, value) {
            Ok(_) => println!("3. {what}: ACCEPTED, which it must not be"),
            Err(_) => println!("3. {what}: refused"),
        }
    }

    // 4. Save, change two settings, apply.
    let now = caps(controls.controls(&device).unwrap().unwrap());
    let saved = Profile {
        format: profiles::FORMAT,
        name: "Self-test".to_string(),
        device: key.clone(),
        saved_at: profiles::now(),
        values: profiles::snapshot(&now),
    };
    profiles.save(saved.clone(), true).expect("save profile");
    let depth_was = depth(&now, INSERT);
    let depth_new = if depth_was > 1500 {
        depth_was - 300
    } else {
        depth_was + 300
    };
    let changes = [
        CapabilityValue::Actuation {
            keys: vec![INSERT],
            depth: depth_new,
        },
        remap(0, &[(INSERT, F13)]),
    ];
    match controls.set_many(&device, changes.to_vec()) {
        Ok(after) => {
            let after = caps(after);
            println!(
                "4. changed: Insert actuation {} -> {} um, Insert types {:#06x}",
                depth_was,
                depth(&after, INSERT),
                code(&after, 0, INSERT)
            );
            let diff = profiles::diff(&after, &saved.values);
            println!("   applying Self-test changes {} values", diff.len());
            match controls.set_many(&device, diff) {
                Ok(applied) => {
                    let applied = caps(applied);
                    println!(
                        "   after apply: actuation {} um, Insert types {:#06x}, matches the profile: {}",
                        depth(&applied, INSERT),
                        code(&applied, 0, INSERT),
                        profiles::snapshot(&applied) == saved.values
                    );
                }
                Err(e) => println!("   APPLY FAILED: {e}"),
            }
        }
        Err(e) => println!("4. change FAILED: {e}"),
    }

    let end = caps(controls.controls(&device).unwrap().unwrap());
    if end == start {
        println!("keyboard is exactly as it started");
    } else {
        println!("DIFFERENCES after the test; putting back what differs");
        let fix = profiles::diff(&end, &profiles::snapshot(&start));
        for v in &fix {
            println!("  {v:?}");
        }
        if let Err(e) = controls.set_many(&device, fix) {
            println!("  RESTORE FAILED: {e}");
        }
    }
}
