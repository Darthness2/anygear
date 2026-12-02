//! Hardware self-test for the profile in a Logitech mouse's onboard memory, on the Superlight
//! through its receiver. It changes the DPI steps, one button and the polling rate through
//! `logitech::apply`, reads each back, and then writes the profile back exactly as it found it
//! (every byte of the sector compared). If anything fails after the first change, the profile
//! is still put back.
//!
//! cargo run -p anygear-core --example superlight_selftest_onboard
//! Never pipe this into `head`: a closed pipe stops it between a change and its restore.
use anygear_core::capability::{ButtonAction, CapabilityState, CapabilityValue, DpiAction};
use anygear_core::hidpp::{Hidpp, HidppError, COLLECTIONS};
use anygear_core::logitech_onboard::{read_profile, write_profile};
use anygear_core::transport::HidTransport;
use anygear_core::{group_devices, logitech, Discovery, HidDiscovery};

type Dev = Hidpp<HidTransport>;

/// Runs a call, waiting while the mouse is asleep so someone can wake it.
fn awake<R>(
    dev: &mut Dev,
    mut f: impl FnMut(&mut Dev) -> Result<R, HidppError>,
) -> Result<R, HidppError> {
    for _ in 0..60 {
        match f(dev) {
            Err(HidppError::NotResponding) => {
                eprintln!("  asleep, move the mouse");
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            other => return other,
        }
    }
    Err(HidppError::NotResponding)
}

fn caps(dev: &mut Dev) -> Vec<CapabilityState> {
    awake(dev, logitech::read_all).expect("read")
}

fn show(caps: &[CapabilityState]) {
    for c in caps {
        println!("  {c:?}");
    }
}

fn stages(caps: &[CapabilityState]) -> (Vec<u16>, u8, u8) {
    caps.iter()
        .find_map(|c| match c {
            CapabilityState::DpiStages {
                stages,
                default,
                shift,
                ..
            } => Some((stages.clone(), *default, *shift)),
            _ => None,
        })
        .expect("DPI steps")
}

fn button(caps: &[CapabilityState], n: usize) -> ButtonAction {
    caps.iter()
        .find_map(|c| match c {
            CapabilityState::MouseButtons { buttons } => Some(buttons[n].action),
            _ => None,
        })
        .expect("buttons")
}

fn rate(caps: &[CapabilityState]) -> u16 {
    caps.iter()
        .find_map(|c| match c {
            CapabilityState::PollingRate { hz, .. } => Some(*hz),
            _ => None,
        })
        .expect("rate")
}

fn dpi(caps: &[CapabilityState]) -> u16 {
    caps.iter()
        .find_map(|c| match c {
            CapabilityState::Dpi { value, .. } => Some(*value),
            _ => None,
        })
        .expect("dpi")
}

fn onboard(caps: &[CapabilityState]) -> bool {
    caps.iter()
        .any(|c| matches!(c, CapabilityState::OnboardMemory { enabled: true }))
}

fn check(ok: bool, what: &str, failures: &mut Vec<String>) {
    println!("  {} {what}", if ok { "ok  " } else { "FAIL" });
    if !ok {
        failures.push(what.to_string());
    }
}

fn main() {
    let devices = group_devices(&HidDiscovery.enumerate().unwrap());
    let receiver = devices
        .iter()
        .find(|d| d.vendor_id == 0x046d && d.product_id == 0xc547)
        .expect("receiver");
    let mut dev = Hidpp::new(HidTransport::open(receiver, &COLLECTIONS).unwrap(), 1);

    println!("before:");
    let before = caps(&mut dev);
    show(&before);
    let original = awake(&mut dev, read_profile).expect("profile");
    println!(
        "profile sector {}, {} bytes, onboard memory {}",
        original.sector,
        original.bytes.len(),
        if onboard(&before) { "on" } else { "off" }
    );
    let on = onboard(&before);
    let mut failures = Vec::new();

    let run = |dev: &mut Dev, failures: &mut Vec<String>| -> Result<(), HidppError> {
        println!("DPI steps 800, 1600, 3200; start at 1600, shift 800");
        awake(dev, |d| {
            logitech::apply(
                d,
                CapabilityValue::DpiStages {
                    stages: vec![800, 1600, 3200],
                    default: 1,
                    shift: 0,
                },
            )
        })?;
        let now = caps(dev);
        check(
            stages(&now) == (vec![800, 1600, 3200], 1, 0),
            "steps read back",
            failures,
        );
        if on {
            check(
                dpi(&now) == 1600,
                "the mouse moved to the new starting step",
                failures,
            );
        }

        println!("Forward button to DPI cycle");
        awake(dev, |d| {
            logitech::apply(
                d,
                CapabilityValue::MouseButton {
                    button: 4,
                    action: ButtonAction::Dpi {
                        action: DpiAction::Cycle,
                    },
                },
            )
        })?;
        let now = caps(dev);
        check(
            button(&now, 4)
                == ButtonAction::Dpi {
                    action: DpiAction::Cycle,
                },
            "button read back",
            failures,
        );

        println!("Refuses to take away the only left click");
        let refused = awake(dev, |d| {
            logitech::apply(
                d,
                CapabilityValue::MouseButton {
                    button: 0,
                    action: ButtonAction::Off,
                },
            )
        });
        check(
            refused == Err(HidppError::NeedsLeftClick),
            "refused",
            failures,
        );
        check(
            button(&caps(dev), 0) == ButtonAction::Mouse { button: 1 },
            "left button unchanged",
            failures,
        );

        if on {
            let to = if rate(&before) == 500 { 1000 } else { 500 };
            println!("Polling rate {to} Hz in the saved profile");
            awake(dev, |d| {
                logitech::apply(d, CapabilityValue::PollingRate(to))
            })?;
            check(
                rate(&caps(dev)) == to,
                "the mouse reports the new rate",
                failures,
            );
        }
        Ok(())
    };
    let result = run(&mut dev, &mut failures);
    if let Err(e) = &result {
        println!("stopped: {e}");
        failures.push(e.to_string());
    }

    println!("putting the profile back");
    awake(&mut dev, |d| write_profile(d, &original, on)).expect("restore");
    let back = awake(&mut dev, read_profile).expect("profile");
    check(
        back.bytes == original.bytes,
        "every byte of the profile is as it was",
        &mut failures,
    );
    let after = caps(&mut dev);
    show(&after);
    let settings = |c: &[CapabilityState]| -> Vec<CapabilityState> {
        c.iter()
            .filter(|c| !matches!(c, CapabilityState::Battery { .. }))
            .cloned()
            .collect()
    };
    check(
        settings(&after) == settings(&before),
        "settings as before",
        &mut failures,
    );

    if failures.is_empty() {
        println!("ALL PASSED");
    } else {
        println!("FAILED: {failures:?}");
        std::process::exit(1);
    }
}
