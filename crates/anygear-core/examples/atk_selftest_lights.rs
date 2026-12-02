//! Hardware check of lighting, per-key colours, keyboard options and polling rate on an ATK
//! RS7 Air, through the definition gate. Each change is made, checked, and put back; at the end
//! the keyboard must read exactly as it started. With `--polling` it also changes the polling
//! rate, which restarts the keyboard twice (8000 -> 4000 -> 8000 Hz).
//!
//! cargo run -p anygear-core --example atk_selftest_lights [-- --polling]
use std::time::Instant;

use anygear_core::controls::{Controls, HidControls};
use anygear_core::store::Store;
use anygear_core::{
    group_devices, CapabilityState, CapabilityValue, ControlsState, Discovery, HidDiscovery,
    KeyColor, KeyboardOptions, LightZone, PhysicalDevice,
};

fn device() -> PhysicalDevice {
    group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x373b && d.product_id == 0x1220)
        .expect("RS7 Air plugged in")
}

fn caps(c: anygear_core::DeviceControls) -> Vec<CapabilityState> {
    match c.state {
        ControlsState::Ready { capabilities } => capabilities,
        ControlsState::NotResponding => panic!("keyboard not responding"),
    }
}

fn zone(caps: &[CapabilityState], id: &str) -> LightZone {
    caps.iter()
        .find_map(|c| match c {
            CapabilityState::Lighting { zones } => zones.iter().find(|z| z.id == id).cloned(),
            _ => None,
        })
        .expect("zone")
}

fn light(z: &LightZone, effect: u8, color: [u8; 3]) -> CapabilityValue {
    CapabilityValue::Lighting {
        zone: z.id.clone(),
        effect,
        brightness: 50,
        speed: z.speed,
        color,
        colorful: false,
    }
}

fn restore(z: &LightZone) -> CapabilityValue {
    CapabilityValue::Lighting {
        zone: z.id.clone(),
        effect: z.effect,
        brightness: z.brightness,
        speed: z.speed,
        color: z.color,
        colorful: z.colorful,
    }
}

fn main() {
    let controls = HidControls::new(Store::new(
        std::env::temp_dir()
            .join("anygear-atk-lights")
            .join("settings.json"),
    ));
    let start = caps(controls.controls(&device()).unwrap().unwrap());
    let options = start
        .iter()
        .find_map(|c| match c {
            CapabilityState::KeyboardOptions(o) => Some(*o),
            _ => None,
        })
        .expect("options");
    let insert_color = start
        .iter()
        .find_map(|c| match c {
            CapabilityState::KeyColors { keys } => keys
                .iter()
                .find(|k| (k.row, k.col) == (0, 13))
                .map(|k| k.color),
            _ => None,
        })
        .expect("Insert's colour");
    let (keys, logo, side) = (
        zone(&start, "keys"),
        zone(&start, "logo"),
        zone(&start, "side"),
    );
    println!(
        "start: keys effect {} {:?} {}%, logo effect {}, side effect {}, {options:?}",
        keys.effect, keys.color, keys.brightness, logo.effect, side.effect
    );

    let flip = |f: fn(&mut KeyboardOptions)| {
        let mut o = options;
        f(&mut o);
        CapabilityValue::KeyboardOptions(o)
    };
    let steps: Vec<(&str, CapabilityValue, CapabilityValue)> = vec![
        (
            "keys: static pink",
            light(&keys, 2, [255, 0, 64]),
            restore(&keys),
        ),
        (
            "logo: static green",
            light(&logo, 3, [0, 255, 0]),
            restore(&logo),
        ),
        (
            "side: breathing blue",
            light(&side, 2, [0, 64, 255]),
            restore(&side),
        ),
        (
            "Insert red",
            CapabilityValue::KeyColors(vec![KeyColor {
                row: 0,
                col: 13,
                color: [255, 0, 0],
            }]),
            CapabilityValue::KeyColors(vec![KeyColor {
                row: 0,
                col: 13,
                color: insert_color,
            }]),
        ),
        (
            "Mac layout",
            flip(|o| o.mac = !o.mac),
            CapabilityValue::KeyboardOptions(options),
        ),
        (
            "Win lock",
            flip(|o| o.win_lock = !o.win_lock),
            CapabilityValue::KeyboardOptions(options),
        ),
        (
            "sleep 5 min",
            flip(|o| o.sleep = 5),
            CapabilityValue::KeyboardOptions(options),
        ),
        (
            "AI Match",
            flip(|o| o.ai_match = !o.ai_match),
            CapabilityValue::KeyboardOptions(options),
        ),
        (
            "anti-accidental",
            flip(|o| o.anti_accidental = !o.anti_accidental),
            CapabilityValue::KeyboardOptions(options),
        ),
    ];
    let mut steps = steps;
    if std::env::args().any(|a| a == "--polling") {
        steps.push((
            "polling 4000 Hz",
            CapabilityValue::PollingRate(4000),
            CapabilityValue::PollingRate(8000),
        ));
    }
    for (name, change, back) in steps {
        let t = Instant::now();
        match controls.set(&device(), change) {
            Ok(_) => println!("{name}: kept ({} ms)", t.elapsed().as_millis()),
            Err(e) => println!("{name}: FAILED: {e}"),
        }
        match controls.set(&device(), back) {
            Ok(_) => println!("  restored"),
            Err(e) => println!("  RESTORE FAILED: {e}"),
        }
    }

    let end = caps(controls.controls(&device()).unwrap().unwrap());
    if end == start {
        println!("keyboard is exactly as it started");
    } else {
        println!("DIFFERENCES after the test:");
        for (a, b) in start.iter().zip(end.iter()) {
            if a != b {
                println!("  before {a:?}\n  after  {b:?}");
            }
        }
    }
}
