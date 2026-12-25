//! Device reports for the evidence library (`evidence/` in the repository): a few safe checks on
//! a connected device, and the report saying how they went.
//!
//! Pure code, so it builds for the browser too. It never talks to a device: the service runs
//! each change through its usual `set`, which checks it against the device's definition, and
//! hands the results back here. A report holds the definition, the model's IDs and interface
//! usages, the device's own name and the results; never a serial number, a device path or
//! anything typed. `evidence/schema/device-report.v1.schema.json` describes the result, and
//! `scripts/evidence.mjs` checks it.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::capability::{ButtonAction, CapabilityState, CapabilityValue, KeyCode, KeyPos};
use crate::definitions::Definition;

/// Whether a check reads a setting or changes it and puts it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    Read,
    Write,
}

/// One check of a guided report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub capability: String,
    pub kind: CheckKind,
    /// For a write, what to ask the person once the change is made; for a read, what was read.
    pub question: String,
    /// The change to make (writes only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<CapabilityValue>,
    /// What puts the setting back as it was (writes only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<CapabilityValue>,
    /// The new and the old setting in plain words or numbers, for the report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Value>,
    /// Whether a read made sense (reads only; the service fills it in for live input).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plausible: Option<bool>,
}

/// What the person saw after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Observed {
    Yes,
    No,
    NotChecked,
}

/// How one check went, as it goes into the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub capability: String,
    pub kind: CheckKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readback_matched: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed: Option<Observed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plausible: Option<bool>,
}

/// Keys a check may borrow for a moment, least used first: Insert, Scroll Lock, Pause, Print
/// Screen, F12 and F11. Never letters, Enter or anything needed to answer.
const SPARE_KEYS: &[(u16, &str)] = &[
    (0x49, "Insert"),
    (0x47, "Scroll Lock"),
    (0x48, "Pause"),
    (0x46, "Print Screen"),
    (0x45, "F12"),
    (0x44, "F11"),
];

/// A key on the first layer a check may change: one of [`SPARE_KEYS`], not in a snap tap pair.
fn spare_key(state: &[CapabilityState]) -> Option<(KeyPos, &'static str)> {
    let paired: Vec<KeyPos> = state
        .iter()
        .find_map(|c| match c {
            CapabilityState::KeyPairs { pairs, .. } => {
                Some(pairs.iter().flat_map(|p| [p.first, p.second]).collect())
            }
            _ => None,
        })
        .unwrap_or_default();
    let codes: Vec<KeyCode> = state
        .iter()
        .find_map(|c| match c {
            CapabilityState::KeyMap { layers, .. } => layers.first().map(|l| l.keys.clone()),
            CapabilityState::Actuation { keys, .. } => Some(
                keys.iter()
                    .map(|k| KeyCode {
                        row: k.row,
                        col: k.col,
                        code: k.code,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    SPARE_KEYS.iter().find_map(|(code, name)| {
        codes
            .iter()
            .map(|k| KeyPos {
                row: k.row,
                col: k.col,
            })
            .zip(codes.iter())
            .find(|(pos, k)| k.code == *code && !paired.contains(pos))
            .map(|(pos, _)| (pos, *name))
    })
}

fn mm(um: u16) -> String {
    format!("{:.2} mm", f64::from(um) / 1000.0)
}

fn read(capability: &str, question: String, plausible: Option<bool>) -> Check {
    Check {
        capability: capability.into(),
        kind: CheckKind::Read,
        question,
        change: None,
        restore: None,
        requested: None,
        original: None,
        plausible,
    }
}

fn write(
    capability: &str,
    change: CapabilityValue,
    restore: CapabilityValue,
    requested: Value,
    original: Value,
    question: String,
) -> Check {
    Check {
        capability: capability.into(),
        kind: CheckKind::Write,
        question,
        change: Some(change),
        restore: Some(restore),
        requested: Some(requested),
        original: Some(original),
        plausible: None,
    }
}

/// The checks to run on a device in its current state: at most one read and one change per
/// capability, each change small, easy to see and put back. Only capabilities the definition
/// lists, and only changes it allows (both ways), are planned. Left out on purpose: rev lights
/// (can't be read back), dead zones, pairs, mod-tap and DKS, per-key colours, keyboard options,
/// layout choices, onboard memory itself, and a keyboard's polling rate (it restarts the
/// keyboard).
pub fn plan(def: &Definition, state: &[CapabilityState]) -> Vec<Check> {
    let mut checks = Vec::new();
    let mouse = def.kind == "mouse";
    let spare = spare_key(state);
    // Where AnyGear can only show what it last set, reading "back" proves nothing.
    let state = state
        .iter()
        .filter(|c| !def.write_only() || matches!(c, CapabilityState::Battery { .. }));
    for cap in state {
        match cap {
            CapabilityState::Battery { percent, .. } => checks.push(read(
                "battery",
                match percent {
                    Some(p) => format!("Battery at {p}%"),
                    None => "Battery level unknown".into(),
                },
                Some(percent.is_some_and(|p| p <= 100)),
            )),
            CapabilityState::Dpi {
                value,
                choices,
                changeable,
            } => {
                let in_range = def
                    .dpi
                    .as_ref()
                    .is_none_or(|r| (r.min..=r.max).contains(value));
                checks.push(read(
                    "dpi",
                    format!("DPI {value}"),
                    Some(*value > 0 && in_range),
                ));
                if *changeable {
                    if let Some(to) = other_dpi(*value, choices) {
                        let slower = to < *value;
                        checks.push(write(
                            "dpi",
                            CapabilityValue::Dpi(to),
                            CapabilityValue::Dpi(*value),
                            json!(to),
                            json!(value),
                            format!(
                                "DPI is now {to} (it was {value}). Move the mouse: is the pointer {}?",
                                if slower { "slower" } else { "faster" }
                            ),
                        ));
                    }
                }
            }
            CapabilityState::PollingRate {
                hz: Some(hz),
                choices,
                changeable,
            } => {
                checks.push(read(
                    "polling_rate",
                    format!("Polling rate {hz} Hz"),
                    Some([125, 250, 500, 1000, 2000, 4000, 8000].contains(hz)),
                ));
                // A keyboard restarts to change it, so only mice are tried.
                if mouse && *changeable {
                    let to = [500, 250, 1000, 125]
                        .into_iter()
                        .find(|r| r != hz && choices.contains(r));
                    if let Some(to) = to {
                        checks.push(write(
                            "polling_rate",
                            CapabilityValue::PollingRate(to),
                            CapabilityValue::PollingRate(*hz),
                            json!(to),
                            json!(hz),
                            format!(
                                "The polling rate is now {to} Hz (it was {hz}). Does the mouse still move and click normally?"
                            ),
                        ));
                    }
                }
            }
            CapabilityState::OnboardMemory { enabled } => checks.push(read(
                "onboard_memory",
                format!("Onboard memory {}", if *enabled { "on" } else { "off" }),
                Some(true),
            )),
            CapabilityState::DpiStages {
                stages,
                default,
                shift,
                min,
                step,
                ..
            } => {
                let i = usize::from(*default);
                checks.push(read(
                    "dpi_stages",
                    format!("{} DPI steps", stages.len()),
                    Some(!stages.is_empty() && i < stages.len()),
                ));
                if let Some(&now) = stages.get(i) {
                    let step = (*step).max(1);
                    let half = (now / 2 / step * step).max(*min);
                    let to = if half != now {
                        half
                    } else {
                        now.saturating_add(now)
                    };
                    let mut changed = stages.clone();
                    changed[i] = to;
                    checks.push(write(
                        "dpi_stages",
                        CapabilityValue::DpiStages {
                            stages: changed,
                            default: *default,
                            shift: *shift,
                        },
                        CapabilityValue::DpiStages {
                            stages: stages.clone(),
                            default: *default,
                            shift: *shift,
                        },
                        json!(format!("starting step {to} DPI")),
                        json!(format!("starting step {now} DPI")),
                        format!(
                            "The DPI step the mouse starts at is now {to} (it was {now}). Move the mouse: is the pointer {}?",
                            if to < now { "slower" } else { "faster" }
                        ),
                    ));
                }
            }
            CapabilityState::MouseButtons { buttons } => {
                checks.push(read(
                    "mouse_buttons",
                    format!("{} buttons", buttons.len()),
                    Some(!buttons.is_empty()),
                ));
                // A side button if there is one, then the middle; never a left click, never one
                // AnyGear can't put back.
                let pick = (3..buttons.len())
                    .chain(2..3.min(buttons.len()))
                    .find(|&i| {
                        !matches!(
                            buttons[i].action,
                            ButtonAction::Mouse { button: 1 }
                                | ButtonAction::Other
                                | ButtonAction::Off
                        )
                    });
                if let Some(i) = pick {
                    let b = &buttons[i];
                    checks.push(write(
                        "mouse_buttons",
                        CapabilityValue::MouseButton {
                            button: i as u8,
                            action: ButtonAction::Off,
                        },
                        CapabilityValue::MouseButton {
                            button: i as u8,
                            action: b.action,
                        },
                        json!(format!("{} turned off", b.name)),
                        json!(b.name),
                        format!(
                            "The {} button is now turned off. Press it: does it do nothing?",
                            b.name
                        ),
                    ));
                }
            }
            CapabilityState::ClickFeel {
                buttons,
                actuation_max,
                rapid_trigger_max,
                haptics_max,
            } => {
                checks.push(read(
                    "click_feel",
                    format!("Click settings of {} buttons", buttons.len()),
                    Some(
                        !buttons.is_empty()
                            && buttons.iter().all(|b| {
                                (1..=*actuation_max).contains(&b.actuation)
                                    && (1..=*rapid_trigger_max).contains(&b.rapid_trigger)
                                    && b.haptics <= *haptics_max
                            }),
                    ),
                ));
                // The right button's click strength: easy to feel, and it still clicks.
                if let Some((i, b)) = buttons.iter().enumerate().next_back() {
                    let to = if b.haptics > 0 { 0 } else { *haptics_max };
                    let value = |haptics| CapabilityValue::ClickFeel {
                        button: i as u8,
                        actuation: b.actuation,
                        rapid_trigger: b.rapid_trigger,
                        haptics,
                    };
                    checks.push(write(
                        "click_feel",
                        value(to),
                        value(b.haptics),
                        json!(format!("{} click strength {to}", b.name)),
                        json!(format!("{} click strength {}", b.name, b.haptics)),
                        format!(
                            "The {} button's click strength is now {to} (it was {}). Press it: does the click feel {}?",
                            b.name.to_lowercase(),
                            b.haptics,
                            if to == 0 { "gone" } else { "stronger" }
                        ),
                    ));
                }
            }
            // The wheel can't report its range: only one AnyGear set can be put back.
            CapabilityState::WheelRange {
                degrees: Some(d),
                min,
                max,
            } => {
                checks.push(read(
                    "wheel_range",
                    format!("Rotation range {d}°"),
                    Some((min..=max).contains(&d)),
                ));
                let to = if *d == 540 { 900 } else { 540 };
                checks.push(write(
                        "wheel_range",
                        CapabilityValue::WheelRange(to),
                        CapabilityValue::WheelRange(*d),
                        json!(to),
                        json!(d),
                        format!(
                            "The rotation range is now {to}° (it was {d}°). Turn the wheel: does it stop at about {}° each way?",
                            to / 2
                        ),
                    ));
            }
            CapabilityState::WheelCentering { percent: Some(p) } => {
                let to = if *p > 0 { 0 } else { 50 };
                checks.push(write(
                    "wheel_centering",
                    CapabilityValue::WheelCentering(to),
                    CapabilityValue::WheelCentering(*p),
                    json!(to),
                    json!(p),
                    if to == 0 {
                        format!("The centring spring is now off (it was {p}%). Turn the wheel and let go: does it stay where it is?")
                    } else {
                        "The centring spring is now at 50% (it was off). Turn the wheel and let go: does it come back to the middle?".into()
                    },
                ));
            }
            CapabilityState::LiveInput { pedals } => checks.push(read(
                "live_input",
                format!("Steering and {} pedals", pedals.len()),
                None,
            )),
            CapabilityState::Actuation { keys, min, max } => {
                checks.push(read(
                    "actuation",
                    format!("Actuation points of {} keys", keys.len()),
                    Some(!keys.is_empty() && keys.iter().all(|k| (min..=max).contains(&&k.depth))),
                ));
                let key = spare.and_then(|(pos, name)| {
                    keys.iter()
                        .find(|k| k.row == pos.row && k.col == pos.col)
                        .map(|k| (k, name))
                });
                if let Some((k, name)) = key {
                    let mid = min / 2 + max / 2;
                    let quarter = (max - min) / 4;
                    let to = if k.depth <= mid {
                        k.depth + quarter
                    } else {
                        k.depth - quarter
                    } / 10
                        * 10;
                    let to = to.clamp(*min, *max);
                    if to != k.depth {
                        let pos = vec![KeyPos {
                            row: k.row,
                            col: k.col,
                        }];
                        checks.push(write(
                            "actuation",
                            CapabilityValue::Actuation {
                                keys: pos.clone(),
                                depth: to,
                            },
                            CapabilityValue::Actuation {
                                keys: pos,
                                depth: k.depth,
                            },
                            json!(format!("{name} at {}", mm(to))),
                            json!(format!("{name} at {}", mm(k.depth))),
                            format!(
                                "{name} now counts as pressed at {} (it was {}). Press it slowly in a text box: does it register {}?",
                                mm(to),
                                mm(k.depth),
                                if to > k.depth { "later" } else { "sooner" }
                            ),
                        ));
                    }
                }
            }
            CapabilityState::RapidTrigger { keys, .. } => {
                let key = spare.and_then(|(pos, name)| {
                    keys.iter()
                        .find(|k| k.row == pos.row && k.col == pos.col)
                        .map(|k| (k, name))
                });
                if let Some((k, name)) = key {
                    let pos = vec![KeyPos {
                        row: k.row,
                        col: k.col,
                    }];
                    let words = |on: bool| if on { "on" } else { "off" };
                    checks.push(write(
                        "rapid_trigger",
                        CapabilityValue::RapidTrigger {
                            keys: pos.clone(),
                            enabled: !k.enabled,
                            press: k.press,
                            release: k.release,
                        },
                        CapabilityValue::RapidTrigger {
                            keys: pos,
                            enabled: k.enabled,
                            press: k.press,
                            release: k.release,
                        },
                        json!(format!("{name} rapid trigger {}", words(!k.enabled))),
                        json!(format!("{name} rapid trigger {}", words(k.enabled))),
                        format!(
                            "Rapid trigger on {name} is now {}. Half-press it and let it up a little, again and again: does it {}?",
                            words(!k.enabled),
                            if k.enabled { "stop repeating" } else { "press again each time" }
                        ),
                    ));
                }
            }
            CapabilityState::Lighting { zones } => {
                checks.push(read(
                    "lighting",
                    format!("{} lighting zones", zones.len()),
                    Some(
                        !zones.is_empty() && zones.iter().all(|z| z.brightness <= z.brightness_max),
                    ),
                ));
                if let Some(z) = zones.iter().find(|z| z.brightness >= 2) {
                    let to = z.brightness / 2;
                    let value = |brightness| CapabilityValue::Lighting {
                        zone: z.id.clone(),
                        effect: z.effect,
                        brightness,
                        speed: z.speed,
                        color: z.color,
                        colorful: z.colorful,
                    };
                    checks.push(write(
                        "lighting",
                        value(to),
                        value(z.brightness),
                        json!(format!("{} brightness {to}", z.id)),
                        json!(format!("{} brightness {}", z.id, z.brightness)),
                        format!(
                            "The {} lighting is now at half its brightness. Did it get dimmer?",
                            z.id
                        ),
                    ));
                }
            }
            CapabilityState::KeyMap { layers, .. } => {
                checks.push(read(
                    "key_map",
                    format!("{} layers", layers.len()),
                    Some(layers.first().is_some_and(|l| !l.keys.is_empty())),
                ));
                if let Some((pos, name)) = spare {
                    let code = layers
                        .first()
                        .and_then(|l| l.keys.iter().find(|k| k.row == pos.row && k.col == pos.col))
                        .map(|k| k.code);
                    if let Some(code) = code {
                        let key = |code| CapabilityValue::KeyMap {
                            layer: 0,
                            keys: vec![KeyCode {
                                row: pos.row,
                                col: pos.col,
                                code,
                            }],
                        };
                        checks.push(write(
                            "key_map",
                            key(0),
                            key(code),
                            json!(format!("{name} does nothing")),
                            json!(name),
                            format!(
                                "{name} now does nothing. Press it (Insert normally switches typing over in a text box): does nothing happen?"
                            ),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    checks.retain(|c| {
        def.capabilities.contains(&c.capability)
            && c.change.as_ref().is_none_or(|v| def.allows_value(v))
            && c.restore.as_ref().is_none_or(|v| def.allows_value(v))
    });
    checks
}

/// Another DPI the mouse takes: about half, or double when half is out of reach.
fn other_dpi(value: u16, choices: &[u16]) -> Option<u16> {
    let nearest = |target: u16| {
        choices
            .iter()
            .copied()
            .filter(|c| *c != value)
            .min_by_key(|c| c.abs_diff(target))
    };
    let lower = nearest(value / 2).filter(|c| *c < value);
    lower.or_else(|| nearest(value.saturating_mul(2)))
}

/// Whether the device, read again after a change, shows that change.
pub fn read_back(value: &CapabilityValue, state: &[CapabilityState]) -> bool {
    state.iter().any(|cap| match (value, cap) {
        (CapabilityValue::Dpi(v), CapabilityState::Dpi { value, .. }) => v == value,
        (CapabilityValue::PollingRate(v), CapabilityState::PollingRate { hz, .. }) => {
            *hz == Some(*v)
        }
        (CapabilityValue::OnboardMemory(v), CapabilityState::OnboardMemory { enabled }) => {
            v == enabled
        }
        (CapabilityValue::WheelRange(v), CapabilityState::WheelRange { degrees, .. }) => {
            *degrees == Some(*v)
        }
        (CapabilityValue::WheelCentering(v), CapabilityState::WheelCentering { percent }) => {
            *percent == Some(*v)
        }
        (
            CapabilityValue::DpiStages {
                stages,
                default,
                shift,
            },
            CapabilityState::DpiStages {
                stages: s,
                default: d,
                shift: h,
                ..
            },
        ) => stages == s && default == d && shift == h,
        (
            CapabilityValue::MouseButton { button, action },
            CapabilityState::MouseButtons { buttons },
        ) => buttons
            .get(usize::from(*button))
            .is_some_and(|b| b.action == *action),
        (
            CapabilityValue::Actuation { keys, depth },
            CapabilityState::Actuation { keys: k, .. },
        ) => keys.iter().all(|p| {
            k.iter()
                .any(|k| k.row == p.row && k.col == p.col && k.depth == *depth)
        }),
        (
            CapabilityValue::RapidTrigger {
                keys,
                enabled,
                press,
                release,
            },
            CapabilityState::RapidTrigger { keys: k, .. },
        ) => keys.iter().all(|p| {
            k.iter().any(|k| {
                k.row == p.row
                    && k.col == p.col
                    && k.enabled == *enabled
                    && k.press == *press
                    && k.release == *release
            })
        }),
        (
            CapabilityValue::Lighting {
                zone, brightness, ..
            },
            CapabilityState::Lighting { zones },
        ) => zones
            .iter()
            .any(|z| &z.id == zone && z.brightness == *brightness),
        (
            CapabilityValue::ClickFeel {
                button,
                actuation,
                rapid_trigger,
                haptics,
            },
            CapabilityState::ClickFeel { buttons, .. },
        ) => buttons.get(usize::from(*button)).is_some_and(|b| {
            (b.actuation, b.rapid_trigger, b.haptics) == (*actuation, *rapid_trigger, *haptics)
        }),
        (CapabilityValue::KeyMap { layer, keys }, CapabilityState::KeyMap { layers, .. }) => layers
            .get(usize::from(*layer))
            .is_some_and(|l| keys.iter().all(|k| l.keys.contains(k))),
        _ => false,
    })
}

/// What a person sees when a setting couldn't be put back: the run stops there.
pub const RESTORE_FAILED: &str = "AnyGear couldn't put this setting back as it was, so the checks stopped here. To put everything back, open AnyGear and apply the “Original” profile from the device's Profiles menu.";

/// How one change went. `restored` is whether putting it back worked and read back: when it
/// didn't, the run must stop, and the error says how to undo everything.
pub fn record(
    check: &Check,
    change_matched: bool,
    observed: Observed,
    restored: Result<bool, String>,
) -> Result<CheckResult, String> {
    match restored {
        Ok(true) => Ok(CheckResult {
            capability: check.capability.clone(),
            kind: CheckKind::Write,
            requested: check.requested.clone(),
            original: check.original.clone(),
            readback_matched: Some(change_matched),
            observed: Some(observed),
            restored: Some(true),
            plausible: None,
        }),
        Ok(false) => Err(RESTORE_FAILED.into()),
        Err(e) => Err(format!("{e} {RESTORE_FAILED}")),
    }
}

/// A read check's result.
pub fn record_read(check: &Check) -> CheckResult {
    CheckResult {
        capability: check.capability.clone(),
        kind: CheckKind::Read,
        requested: None,
        original: None,
        readback_matched: None,
        observed: None,
        restored: None,
        plausible: Some(check.plausible.unwrap_or(false)),
    }
}

/// What the report says about the device. There is deliberately no field for a serial number
/// or a device path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceFacts {
    pub definition_id: String,
    pub vendor_id: u16,
    /// The USB product ID (for a receiver, the receiver's).
    pub product_id: u16,
    /// For a device paired to a receiver, the ID its definition matches it by.
    pub wireless_id: Option<u16>,
    /// The product name the device reports.
    pub name: Option<String>,
    /// Each interface's usage page and usage.
    pub interfaces: Vec<(u16, u16)>,
}

/// Where AnyGear ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    pub version: String,
    /// "desktop" or "web".
    pub platform: String,
    /// "Windows", "macOS", "Linux" or "ChromeOS", never a version.
    pub os: String,
    /// "Edge 137" on the website.
    pub browser: Option<String>,
}

/// The operating system this was built for, as a report names it.
pub fn this_os() -> Option<&'static str> {
    match std::env::consts::OS {
        "windows" => Some("Windows"),
        "macos" => Some("macOS"),
        "linux" => Some("Linux"),
        _ => None,
    }
}

/// `YYYY-MM-DD` for a time in seconds since 1970 (UTC).
pub fn date(unix_secs: u64) -> String {
    // Howard Hinnant's days-to-civil algorithm.
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Eight hex digits that tell this report apart from others made the same day.
pub fn report_tag(unix_secs: u64, facts: &DeviceFacts, results: &[CheckResult]) -> String {
    // FNV-1a over the time and what the report says: no randomness needed, and no secret in it.
    let mut hash: u32 = 0x811c_9dc5;
    let text = format!(
        "{unix_secs}{}{}",
        facts.definition_id,
        serde_json::to_string(results).unwrap_or_default()
    );
    for byte in text.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

fn hex(n: u16) -> Value {
    json!(format!("{n:04x}"))
}

/// The report as `evidence/schema/device-report.v1.schema.json` describes it, without a
/// `reporter` (that is the GitHub login of whoever sends it, added when it is filed).
pub fn assemble(
    def: &Definition,
    facts: &DeviceFacts,
    env: &Environment,
    results: &[CheckResult],
    notes: Option<&str>,
    unix_secs: u64,
) -> Result<Value, String> {
    if results.is_empty() {
        return Err("A report needs at least one check.".into());
    }
    if let Some(bad) = results
        .iter()
        .find(|r| !def.capabilities.contains(&r.capability))
    {
        return Err(format!(
            "{} doesn't list {}, so it can't be in its report.",
            def.name, bad.capability
        ));
    }
    let worked = |r: &CheckResult| match r.kind {
        CheckKind::Read => r.plausible == Some(true),
        CheckKind::Write => r.readback_matched == Some(true) && r.observed != Some(Observed::No),
    };
    let good = results.iter().filter(|r| worked(r)).count();
    let result = match good {
        0 => "nothing_worked",
        n if n == results.len() => "all_worked",
        _ => "some_worked",
    };
    let checks: Vec<Value> = results
        .iter()
        .map(|r| {
            let mut c = Map::new();
            c.insert("capability".into(), json!(r.capability));
            match r.kind {
                CheckKind::Read => {
                    c.insert("kind".into(), json!("read"));
                    c.insert("plausible".into(), json!(r.plausible == Some(true)));
                }
                CheckKind::Write => {
                    c.insert("kind".into(), json!("write"));
                    if let Some(v) = &r.requested {
                        c.insert("requested".into(), short(v));
                    }
                    if let Some(v) = &r.original {
                        c.insert("original".into(), short(v));
                    }
                    c.insert(
                        "readback_matched".into(),
                        json!(r.readback_matched == Some(true)),
                    );
                    c.insert(
                        "observed".into(),
                        json!(r.observed.unwrap_or(Observed::NotChecked)),
                    );
                    c.insert("restored".into(), json!(r.restored == Some(true)));
                }
            }
            Value::Object(c)
        })
        .collect();
    let mut device = Map::new();
    device.insert("definition_id".into(), json!(def.id));
    device.insert("vendor_id".into(), hex(facts.vendor_id));
    device.insert("product_id".into(), hex(facts.product_id));
    if let Some(w) = facts.wireless_id {
        device.insert("wireless_id".into(), hex(w));
    }
    device.insert(
        "connection".into(),
        json!(if facts.wireless_id.is_some() {
            "receiver"
        } else {
            "usb"
        }),
    );
    if let Some(name) = facts
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        device.insert(
            "name_string".into(),
            json!(name.chars().take(100).collect::<String>()),
        );
    }
    let mut interfaces: Vec<(u16, u16)> = facts.interfaces.clone();
    interfaces.sort_unstable();
    interfaces.dedup();
    device.insert(
        "interfaces".into(),
        Value::Array(
            interfaces
                .into_iter()
                .take(16)
                .map(|(page, usage)| json!({ "usage_page": format!("{page:04x}"), "usage": format!("{usage:04x}") }))
                .collect(),
        ),
    );
    let mut anygear = Map::new();
    anygear.insert("version".into(), json!(env.version));
    anygear.insert("platform".into(), json!(env.platform));
    anygear.insert("os".into(), json!(env.os));
    if let Some(b) = &env.browser {
        anygear.insert("browser".into(), json!(b));
    }
    let created = date(unix_secs);
    let mut report = Map::new();
    report.insert("schema_version".into(), json!(1));
    report.insert(
        "report_id".into(),
        json!(format!(
            "r-{}-{}",
            created.replace('-', ""),
            report_tag(unix_secs, facts, results)
        )),
    );
    report.insert("created".into(), json!(created));
    report.insert("source".into(), json!("user"));
    report.insert("anygear".into(), Value::Object(anygear));
    report.insert("device".into(), Value::Object(device));
    report.insert("result".into(), json!(result));
    report.insert("checks".into(), Value::Array(checks));
    if let Some(notes) = notes.map(str::trim).filter(|n| !n.is_empty()) {
        report.insert(
            "notes".into(),
            json!(notes
                .chars()
                .filter(|c| !c.is_control() || *c == '\n')
                .take(1000)
                .collect::<String>()),
        );
    }
    Ok(Value::Object(report))
}

/// A requested or original value as the schema takes it: a number, a yes/no or up to 120
/// characters of text.
fn short(v: &Value) -> Value {
    match v {
        Value::Number(_) | Value::Bool(_) => v.clone(),
        Value::String(s) => json!(s.chars().take(120).collect::<String>()),
        other => json!(other.to_string().chars().take(120).collect::<String>()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{KeyDepth, KeyLayer, KeyRapid, LightZone, MouseButton};
    use crate::definitions;

    fn def(id: &str) -> Definition {
        definitions::all().into_iter().find(|d| d.id == id).unwrap()
    }

    fn superlight_state() -> Vec<CapabilityState> {
        vec![
            CapabilityState::Battery {
                percent: Some(80),
                charging: false,
            },
            CapabilityState::Dpi {
                value: 1600,
                choices: (100..=25600).step_by(50).collect(),
                changeable: true,
            },
            CapabilityState::PollingRate {
                hz: Some(1000),
                choices: vec![125, 250, 500, 1000],
                changeable: true,
            },
            CapabilityState::OnboardMemory { enabled: false },
            CapabilityState::DpiStages {
                stages: vec![400, 800, 1600],
                default: 1,
                shift: 0,
                min: 100,
                max: 25600,
                step: 50,
                choices: Vec::new(),
                fixed: false,
            },
            CapabilityState::MouseButtons {
                buttons: ["Left", "Right", "Middle", "Back", "Forward"]
                    .iter()
                    .enumerate()
                    .map(|(i, n)| MouseButton {
                        name: n.to_string(),
                        action: ButtonAction::Mouse {
                            button: i as u8 + 1,
                        },
                    })
                    .collect(),
            },
        ]
    }

    fn insert_layer() -> Vec<KeyCode> {
        vec![
            KeyCode {
                row: 0,
                col: 0,
                code: 0x29,
            },
            KeyCode {
                row: 1,
                col: 14,
                code: 0x49,
            },
        ]
    }

    #[test]
    fn a_mouse_gets_safe_checks_that_its_definition_allows() {
        let def = def("logitech-g-pro-x-superlight");
        let checks = plan(&def, &superlight_state());
        let writes: Vec<_> = checks
            .iter()
            .filter(|c| c.kind == CheckKind::Write)
            .map(|c| (c.capability.as_str(), c.change.clone().unwrap()))
            .collect();
        assert!(writes.contains(&("dpi", CapabilityValue::Dpi(800))));
        assert!(writes.contains(&("polling_rate", CapabilityValue::PollingRate(500))));
        // The Back button is turned off; the left click is never touched.
        assert!(writes.contains(&(
            "mouse_buttons",
            CapabilityValue::MouseButton {
                button: 3,
                action: ButtonAction::Off
            }
        )));
        assert!(writes.contains(&(
            "dpi_stages",
            CapabilityValue::DpiStages {
                stages: vec![400, 400, 1600],
                default: 1,
                shift: 0
            }
        )));
        assert!(!writes.iter().any(|(c, _)| *c == "onboard_memory"));
        for c in &checks {
            assert!(def.capabilities.contains(&c.capability));
            if let Some(v) = &c.change {
                assert!(def.allows_value(v) && def.allows_value(c.restore.as_ref().unwrap()));
            }
        }
    }

    #[test]
    fn nothing_is_planned_for_a_capability_the_definition_lacks() {
        // The G29 lists no DPI: a stray DPI state is left alone.
        let def = def("logitech-g29");
        let state = vec![
            CapabilityState::Dpi {
                value: 800,
                choices: vec![400, 800],
                changeable: true,
            },
            CapabilityState::WheelRange {
                degrees: Some(900),
                min: 40,
                max: 900,
            },
            CapabilityState::WheelCentering { percent: None },
            CapabilityState::LiveInput {
                pedals: vec!["Gas".into()],
            },
        ];
        let checks = plan(&def, &state);
        assert!(checks.iter().all(|c| c.capability != "dpi"));
        assert!(checks
            .iter()
            .any(|c| c.change == Some(CapabilityValue::WheelRange(540))));
        // Centring AnyGear never set can't be put back, so it isn't tried.
        assert!(checks.iter().all(|c| c.capability != "wheel_centering"));
        assert!(checks
            .iter()
            .any(|c| c.capability == "live_input" && c.kind == CheckKind::Read));
    }

    #[test]
    fn a_keyboard_borrows_insert_and_never_its_polling_rate() {
        let def = def("atk-rs7-air");
        let ins = KeyPos { row: 1, col: 14 };
        let state = vec![
            CapabilityState::Actuation {
                keys: vec![
                    KeyDepth {
                        row: 0,
                        col: 0,
                        code: 0x29,
                        depth: 1200,
                    },
                    KeyDepth {
                        row: 1,
                        col: 14,
                        code: 0x49,
                        depth: 1200,
                    },
                ],
                min: 100,
                max: 3300,
            },
            CapabilityState::RapidTrigger {
                keys: vec![KeyRapid {
                    row: 1,
                    col: 14,
                    enabled: false,
                    press: 300,
                    release: 300,
                }],
                min: 1,
                max: 3300,
            },
            CapabilityState::PollingRate {
                hz: Some(8000),
                choices: vec![1000, 2000, 4000, 8000],
                changeable: true,
            },
            CapabilityState::KeyMap {
                layers: vec![KeyLayer {
                    name: "Windows".into(),
                    keys: insert_layer(),
                }],
                layout: Vec::new(),
                layout_options: None,
            },
        ];
        let checks = plan(&def, &state);
        assert!(checks
            .iter()
            .all(|c| !(c.capability == "polling_rate" && c.kind == CheckKind::Write)));
        let actuation = checks
            .iter()
            .find(|c| c.capability == "actuation" && c.kind == CheckKind::Write)
            .unwrap();
        assert_eq!(
            actuation.change,
            Some(CapabilityValue::Actuation {
                keys: vec![ins],
                depth: 2000
            })
        );
        let keymap = checks
            .iter()
            .find(|c| c.capability == "key_map" && c.kind == CheckKind::Write)
            .unwrap();
        assert_eq!(
            keymap.restore,
            Some(CapabilityValue::KeyMap {
                layer: 0,
                keys: vec![KeyCode {
                    row: 1,
                    col: 14,
                    code: 0x49
                }]
            })
        );
        assert!(checks.iter().any(|c| c.capability == "rapid_trigger"));
    }

    #[test]
    fn lighting_is_dimmed_to_half() {
        let def = def("atk-rs7-air");
        let zone = LightZone {
            id: "keys".into(),
            effect: 3,
            effects: Vec::new(),
            brightness: 80,
            brightness_max: 100,
            speed: 3,
            speed_max: 4,
            color: [255, 0, 0],
            colorful: false,
        };
        let checks = plan(
            &def,
            &[CapabilityState::Lighting {
                zones: vec![zone.clone()],
            }],
        );
        let dim = checks.iter().find(|c| c.kind == CheckKind::Write).unwrap();
        let mut after = zone;
        after.brightness = 40;
        assert!(read_back(
            dim.change.as_ref().unwrap(),
            &[CapabilityState::Lighting { zones: vec![after] }]
        ));
    }

    #[test]
    fn read_back_compares_only_what_was_changed() {
        let state = superlight_state();
        assert!(read_back(&CapabilityValue::Dpi(1600), &state));
        assert!(!read_back(&CapabilityValue::Dpi(800), &state));
        assert!(read_back(
            &CapabilityValue::MouseButton {
                button: 3,
                action: ButtonAction::Mouse { button: 4 }
            },
            &state
        ));
        assert!(!read_back(&CapabilityValue::WheelRange(900), &state));
    }

    #[test]
    fn a_failed_restore_stops_the_run_and_says_how_to_undo_everything() {
        let check = plan(&def("logitech-g-pro-x-superlight"), &superlight_state())
            .into_iter()
            .find(|c| c.capability == "dpi" && c.kind == CheckKind::Write)
            .unwrap();
        let err = record(&check, true, Observed::Yes, Ok(false)).unwrap_err();
        assert!(err.contains("“Original” profile"));
        let err = record(
            &check,
            true,
            Observed::Yes,
            Err("The mouse didn't answer.".into()),
        )
        .unwrap_err();
        assert!(err.starts_with("The mouse didn't answer.") && err.contains("Original"));
        let ok = record(&check, true, Observed::Yes, Ok(true)).unwrap();
        assert_eq!(ok.readback_matched, Some(true));
    }

    fn facts() -> DeviceFacts {
        DeviceFacts {
            definition_id: "logitech-g-pro-x-superlight".into(),
            vendor_id: 0x046d,
            product_id: 0xc547,
            wireless_id: Some(0x4093),
            name: Some("USB Receiver".into()),
            interfaces: vec![(0xff00, 2), (0xff00, 1), (0x0001, 2)],
        }
    }

    fn env() -> Environment {
        Environment {
            version: "0.9.0".into(),
            platform: "desktop".into(),
            os: "Windows".into(),
            browser: None,
        }
    }

    /// A whole run against the state above: the report the service would give back.
    fn run() -> Value {
        let def = def("logitech-g-pro-x-superlight");
        let results: Vec<CheckResult> = plan(&def, &superlight_state())
            .iter()
            .map(|c| match c.kind {
                CheckKind::Read => record_read(c),
                CheckKind::Write => record(c, true, Observed::Yes, Ok(true)).unwrap(),
            })
            .collect();
        // 2026-12-04 12:00 UTC.
        assemble(
            &def,
            &facts(),
            &env(),
            &results,
            Some("Works well."),
            1_796_385_600,
        )
        .unwrap()
    }

    #[test]
    fn the_report_matches_the_schema_fixture() {
        // tests/evidence.test.ts checks this same file against the schema and the lint, so the
        // Rust builder and the evidence script can't drift apart.
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/evidence/from-core.json"
        ))
        .unwrap();
        assert_eq!(
            run(),
            fixture,
            "{}",
            serde_json::to_string_pretty(&run()).unwrap()
        );
    }

    #[test]
    fn a_report_never_holds_a_serial_number_or_path() {
        let text = serde_json::to_string(&run()).unwrap();
        for word in ["serial", "path", "container", "\\\\", "/dev/"] {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }

    #[test]
    fn a_report_refuses_a_capability_its_definition_lacks() {
        let def = def("logitech-g29");
        let results = vec![CheckResult {
            capability: "dpi".into(),
            kind: CheckKind::Read,
            requested: None,
            original: None,
            readback_matched: None,
            observed: None,
            restored: None,
            plausible: Some(true),
        }];
        assert!(assemble(&def, &facts(), &env(), &results, None, 0).is_err());
    }

    #[test]
    fn dates_are_days_in_utc() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_796_385_600), "2026-12-04");
        assert_eq!(date(951_782_400), "2000-02-29");
    }
}
