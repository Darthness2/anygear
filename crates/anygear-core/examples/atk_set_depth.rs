//! Sets one key's actuation point on an ATK RS7 Air through the definition gate, then reads it
//! back. For manual checks and for putting a key back after testing.
//!
//! cargo run -p anygear-core --example atk_set_depth <row> <col> <micrometres>
use anygear_core::controls::{Controls, HidControls};
use anygear_core::store::Store;
use anygear_core::{
    group_devices, CapabilityState, CapabilityValue, ControlsState, Discovery, HidDiscovery, KeyPos,
};

fn main() {
    let args: Vec<u16> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("numbers"))
        .collect();
    let [row, col, depth] = args[..] else {
        panic!("usage: atk_set_depth <row> <col> <micrometres>");
    };
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in");
    let controls = HidControls::new(Store::new(
        std::env::temp_dir()
            .join("anygear-atk-set")
            .join("settings.json"),
    ));
    let key = KeyPos {
        row: row as u8,
        col: col as u8,
    };
    let after = controls
        .set(
            &device,
            CapabilityValue::Actuation {
                keys: vec![key],
                depth,
            },
        )
        .expect("the keyboard accepted the change");
    let ControlsState::Ready { capabilities } = after.state else {
        panic!("keyboard not responding")
    };
    for cap in capabilities {
        if let CapabilityState::Actuation { keys, .. } = cap {
            let k = keys
                .iter()
                .find(|k| k.row == key.row && k.col == key.col)
                .expect("key on the keyboard");
            println!("row {} col {} now actuates at {} um", k.row, k.col, k.depth);
        }
    }
}
