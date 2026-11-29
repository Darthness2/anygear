//! Hardware check of mod-tap, toggle and DKS on an ATK RS7 Air, through the definition gate.
//! Puts each on the Insert key, checks the keyboard reports it back, turns Insert back into a
//! plain key, and confirms the keyboard ends exactly as it started.
//!
//! cargo run -p anygear-core --example atk_selftest_keys
use anygear_core::controls::{Controls, HidControls};
use anygear_core::store::Store;
use anygear_core::{
    group_devices, CapabilityState, CapabilityValue, ControlsState, Discovery, DksAction,
    HidDiscovery, KeyPos, TapHoldKind,
};

fn caps(c: anygear_core::DeviceControls) -> Vec<CapabilityState> {
    match c.state {
        ControlsState::Ready { capabilities } => capabilities,
        ControlsState::NotResponding => panic!("keyboard not responding"),
    }
}

fn main() {
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let controls = HidControls::new(Store::new(
        std::env::temp_dir()
            .join("anygear-atk-keys")
            .join("settings.json"),
    ));
    let start = caps(controls.controls(&device).unwrap().unwrap());
    let insert = KeyPos { row: 0, col: 13 };
    let plain = CapabilityValue::PlainKey {
        key: insert,
        code: 0x49,
    };
    let on_insert = |caps: &[CapabilityState]| -> String {
        let mut out = Vec::new();
        for c in caps {
            match c {
                CapabilityState::TapHold { keys, .. } => {
                    for k in keys.iter().filter(|k| (k.row, k.col) == (0, 13)) {
                        out.push(format!(
                            "{:?} tap {:#x} hold {:#x} term {} ms",
                            k.kind, k.tap, k.hold, k.term
                        ));
                    }
                }
                CapabilityState::Dks { keys, .. } => {
                    for k in keys.iter().filter(|k| (k.row, k.col) == (0, 13)) {
                        out.push(format!(
                            "DKS {:?} top {} bottom {}",
                            k.actions, k.top, k.bottom
                        ));
                    }
                }
                CapabilityState::Actuation { keys, .. } => {
                    if let Some(k) = keys.iter().find(|k| (k.row, k.col) == (0, 13)) {
                        out.push(format!("keycode {:#06x}", k.code));
                    }
                }
                _ => {}
            }
        }
        out.join("; ")
    };
    println!("before: {}", on_insert(&start));

    let steps = [
        (
            "mod-tap",
            CapabilityValue::TapHold {
                key: insert,
                kind: TapHoldKind::ModTap,
                tap: 0x49,
                hold: 0xe1,
                term: 200,
            },
        ),
        (
            "toggle",
            CapabilityValue::TapHold {
                key: insert,
                kind: TapHoldKind::Toggle,
                tap: 0x49,
                hold: 0,
                term: 250,
            },
        ),
        (
            "DKS",
            CapabilityValue::Dks {
                key: insert,
                actions: vec![
                    DksAction {
                        code: 0x49,
                        status: 0xff,
                    },
                    DksAction {
                        code: 0xe1,
                        status: 0x08,
                    },
                ],
            },
        ),
    ];
    for (name, value) in steps {
        match controls.set(&device, value) {
            Ok(after) => println!("{name}: kept -> {}", on_insert(&caps(after))),
            Err(e) => println!("{name}: FAILED: {e}"),
        }
        match controls.set(&device, plain.clone()) {
            Ok(after) => println!("  back to plain -> {}", on_insert(&caps(after))),
            Err(e) => println!("  RESTORE FAILED: {e}"),
        }
    }

    let end = caps(controls.controls(&device).unwrap().unwrap());
    println!(
        "{}",
        if end == start {
            "keyboard is exactly as it started"
        } else {
            "DIFFERENCES after the test"
        }
    );
}
