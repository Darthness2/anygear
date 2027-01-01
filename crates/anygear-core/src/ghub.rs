//! Reading Logitech G HUB's saved profiles, to make AnyGear profiles from them.
//!
//! G HUB keeps one JSON document (in `settings.db`, which the desktop app opens). Its `profiles`
//! belong to `applications` and put `cards` (a DPI table, a macro, a wheel's range) in `slots`
//! such as `proxwirelessmouse_g4_m1`: the device, the button, the mode, and `_shifted` for
//! G HUB's second layer. Simple actions have no card: their id spells them out (`built_in`).
//!
//! The document also holds serial numbers, account details and every game found on the computer.
//! Only what a profile needs is read, and none of the rest is kept, logged or sent anywhere.
//!
//! Where the facts come from: a real settings file (profiles, slots, DPI tables, polling rate,
//! mouse buttons, keystroke cards, wheel settings) and, for what that file didn't use, public
//! write-ups: the gist by TheoKondak on moving G HUB profiles (recorded macros, application
//! paths) and better-logihub's notes (other built-in ids, media and system names). The second
//! group hasn't been checked against a real file.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde_json::Value;

use crate::capability::{ButtonAction, CapabilityState, CapabilityValue, DpiAction};
use crate::definitions;
use crate::macros::{self, Macro, Repeat, Step};
use crate::profiles::clean_app;

const SLOTS: &str = include_str!("../../../definitions/ghub-slots.tsv");
const BUILT_IN: &str = "0f82f693-5b78-4cf5-867e-";
/// Names are for people to read; longer ones are cut where they are kept.
const MAX_NAME: usize = 40;
/// A wait added to a macro that repeats without any, which AnyGear wouldn't play.
const REPEAT_WAIT: u32 = 50;
/// Far more than anyone has; keeps a damaged file from filling the list.
const MAX_PROFILES: usize = 200;

/// What G HUB calls a device, by AnyGear's definition id; empty when that isn't known.
pub fn slot_names(definition: &str) -> Vec<&'static str> {
    SLOTS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .find(|(id, _)| *id == definition)
        .map(|(_, names)| names.split_whitespace().collect())
        .unwrap_or_default()
}

/// One G HUB profile as it would be in AnyGear, for one device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Converted {
    /// G HUB's id for the profile, to choose it by.
    pub id: String,
    pub name: String,
    /// The program G HUB switches to it for, when the file says which.
    pub app: Option<String>,
    pub values: Vec<CapabilityValue>,
    /// Macros its buttons play, with the trigger keys the buttons send.
    pub macros: Vec<Macro>,
    /// What comes over, in words for people.
    pub brought: Vec<String>,
    /// What doesn't, and why.
    pub left: Vec<String>,
}

/// The G HUB profiles that have settings for this device, converted. `only` picks some by id;
/// trigger keys are shared out among those. `kept` is the macros AnyGear already has.
pub fn convert(
    json: &str,
    definition: &str,
    caps: &[CapabilityState],
    kept: &[Macro],
    only: Option<&[String]>,
) -> Result<Vec<Converted>, String> {
    let doc: Value = serde_json::from_str(json).map_err(|_| NOT_GHUB.to_string())?;
    let profiles = doc["profiles"]["profiles"].as_array().ok_or(NOT_GHUB)?;
    let devices = slot_names(definition);
    if devices.is_empty() {
        return Err("AnyGear doesn't know what G HUB calls this device, so it can't find its settings there.".into());
    }
    let cards: HashMap<&str, &Value> = list(&doc["cards"]["cards"])
        .filter_map(|c| Some((c["id"].as_str()?, c)))
        .collect();
    let apps: HashMap<&str, &Value> = list(&doc["applications"]["applications"])
        .filter_map(|a| Some((a["applicationId"].as_str()?, a)))
        .collect();
    let mut triggers = Triggers::new(kept);
    Ok(profiles
        .iter()
        .filter(|p| {
            only.is_none_or(|ids| {
                p["id"]
                    .as_str()
                    .is_some_and(|id| ids.iter().any(|i| i == id))
            })
        })
        .filter_map(|p| one(p, &devices, definition, caps, &cards, &apps, &mut triggers))
        .take(MAX_PROFILES)
        .collect())
}

const NOT_GHUB: &str = "That isn't a G HUB settings file AnyGear can read.";

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// A whole number, which G HUB writes as a number or, for its longer kinds, as text. It leaves
/// zeros out altogether, so a missing one is for the caller to decide.
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn cut(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    clean
        .trim()
        .chars()
        .take(MAX_NAME)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// A slot of this device: what it is for, and whether it is on G HUB's G-Shift layer.
enum Slot<'a> {
    Button { number: u8, mode: u8, shifted: bool },
    Settings(&'a str),
}

fn slot<'a>(id: &'a str, devices: &[&str]) -> Option<Slot<'a>> {
    // The underscore matters: "g502x" is another device than "g502x-plus".
    let rest = devices
        .iter()
        .find_map(|d| id.strip_prefix(d)?.strip_prefix('_'))?;
    let (base, shifted) = match rest.strip_suffix("_shifted") {
        Some(base) => (base, true),
        None => (rest, false),
    };
    let button = base
        .strip_prefix('g')
        .and_then(|b| b.split_once("_m"))
        .and_then(|(n, m)| Some((n.parse().ok()?, m.parse().ok()?)));
    Some(match button {
        Some((number, mode)) => Slot::Button {
            number,
            mode,
            shifted,
        },
        None => Slot::Settings(rest),
    })
}

/// What a button's card comes to in AnyGear.
enum Act {
    Do(ButtonAction),
    Play(Macro),
    /// As the device has it: nothing to bring over.
    AsItIs,
    /// Can't be brought over; why, to finish "Back: ...".
    Left(String),
}

fn one(
    profile: &Value,
    devices: &[&str],
    definition: &str,
    caps: &[CapabilityState],
    cards: &HashMap<&str, &Value>,
    apps: &HashMap<&str, &Value>,
    triggers: &mut Triggers,
) -> Option<Converted> {
    // By slot, so the same file always gives the same profile.
    let slots: BTreeMap<&str, &str> = list(&profile["assignments"])
        .filter_map(|a| Some((a["slotId"].as_str()?, a["cardId"].as_str()?)))
        .filter(|(s, _)| slot(s, devices).is_some())
        .collect();
    if slots.is_empty() {
        return None;
    }
    let app = profile["applicationId"].as_str().and_then(|a| apps.get(a));
    let mut out = Converted {
        id: profile["id"].as_str()?.to_string(),
        name: name(profile, app.copied()),
        app: app.and_then(|a| program(a)),
        values: Vec::new(),
        macros: Vec::new(),
        brought: Vec::new(),
        left: Vec::new(),
    };
    let mut buttons: Vec<(u8, ButtonAction)> = Vec::new();
    let mut second_layer = 0usize;
    for (id, card_id) in slots {
        let card = cards.get(card_id).copied();
        match slot(id, devices)? {
            Slot::Button {
                number,
                mode,
                shifted,
            } => {
                let act = action(card_id, card);
                if shifted || mode != 1 {
                    second_layer += usize::from(!matches!(act, Act::AsItIs));
                    continue;
                }
                out.button(number, act, caps, triggers, &mut buttons);
            }
            Slot::Settings(what) => {
                let Some(card) = card else { continue };
                match card["attribute"].as_str() {
                    Some("MOUSE_SETTINGS") => out.mouse(&card["mouseSettings"], caps),
                    Some("WHEEL_SETTINGS") => out.wheel(&card["wheelSettings"], caps),
                    Some("PEDAL_SETTINGS") => out.pedals(&card["pedalSettings"]),
                    Some(a) if a.contains("LIGHTING") => {
                        out.leave("Lighting: set it on the Lighting tab")
                    }
                    Some(a) if a.starts_with("INPUT_") => out.leave(
                        "Buttons: this G HUB version saves them in a way AnyGear can't read yet",
                    ),
                    _ if what.contains("lighting") => {
                        out.leave("Lighting: set it on the Lighting tab")
                    }
                    _ => {}
                }
            }
        }
    }
    if ["lightingCard", "syncLightingCard"]
        .iter()
        .any(|k| profile[*k].as_str().is_some_and(|c| cards.contains_key(c)))
        && caps
            .iter()
            .any(|c| matches!(c, CapabilityState::Lighting { .. }))
    {
        out.leave("Lighting: set it on the Lighting tab");
    }
    if second_layer > 0 {
        out.leave(&format!(
            "G-Shift: AnyGear has no second layer for buttons, so {second_layer} on it {} left out",
            if second_layer == 1 { "is" } else { "are" }
        ));
    }
    if !buttons.is_empty() {
        out.brought.push(match buttons.len() {
            1 => "1 button".into(),
            n => format!("{n} buttons"),
        });
        // The mouse refuses a change that leaves no left click, so the button that clicks left
        // is set before the others.
        buttons.sort_by_key(|(_, a)| *a != ButtonAction::Mouse { button: 1 });
        out.values.extend(
            buttons
                .into_iter()
                .map(|(button, action)| CapabilityValue::MouseButton { button, action }),
        );
    }
    out.memory(caps);
    // The same gate every change goes through; nothing above should fail it.
    let def = definitions::by_id(definition)?;
    let before = out.values.len();
    out.values.retain(|v| def.allows_value(v));
    if out.values.len() < before {
        out.leave("Some settings this device doesn't take");
    }
    Some(out)
}

impl Converted {
    fn leave(&mut self, why: &str) {
        if !self.left.iter().any(|l| l == why) {
            self.left.push(why.to_string());
        }
    }

    fn button(
        &mut self,
        number: u8,
        act: Act,
        caps: &[CapabilityState],
        triggers: &mut Triggers,
        buttons: &mut Vec<(u8, ButtonAction)>,
    ) {
        if matches!(act, Act::AsItIs) {
            return;
        }
        let Some(known) = caps.iter().find_map(|c| match c {
            CapabilityState::MouseButtons { buttons } => Some(buttons),
            _ => None,
        }) else {
            return self.leave("Buttons: AnyGear can't change this device's buttons");
        };
        // G HUB counts buttons from G1 in the order the mouse's own memory does.
        let Some((index, button)) = number
            .checked_sub(1)
            .and_then(|i| Some((i, known.get(usize::from(i))?)))
        else {
            return self.leave(&format!("Button G{number}: AnyGear can't change it"));
        };
        let action = match act {
            Act::Do(action) => action,
            Act::Play(m) => {
                let Some(m) = triggers.give(m) else {
                    return self.leave(&format!(
                        "{}: all twelve macro keys (F13 to F24) are in use",
                        button.name
                    ));
                };
                let key = m.trigger.unwrap_or(macros::F13);
                if !self.macros.contains(&m) {
                    self.brought.push(format!("Macro “{}”", m.name));
                    self.macros.push(m);
                }
                ButtonAction::Key { modifiers: 0, key }
            }
            Act::Left(why) => return self.leave(&format!("{}: {why}", button.name)),
            Act::AsItIs => return,
        };
        buttons.push((index, action));
    }

    fn mouse(&mut self, settings: &Value, caps: &[CapabilityState]) {
        let table = &settings["dpiTable"];
        let dpi = |v: &Value| number(v).and_then(|n| u16::try_from(n).ok());
        let choices = caps.iter().find_map(|c| match c {
            CapabilityState::Dpi { choices, .. } => Some(choices),
            _ => None,
        });
        let takes = |d: &u16| choices.is_none_or(|c| c.contains(d));
        let levels: Vec<u16> = list(&table["levels"]).filter_map(dpi).collect();
        let start = dpi(&table["defaultDpi"]).or_else(|| dpi(&table["activeDpi"]));
        let steps = caps.iter().find_map(|c| match c {
            CapabilityState::DpiStages {
                shift,
                fixed: false,
                ..
            } => Some(*shift),
            _ => None,
        });
        if let Some(shift_now) = steps {
            if levels.is_empty() {
                // Nothing saved.
            } else if levels.len() > 5 || !levels.iter().all(takes) {
                self.leave("DPI steps: this mouse doesn't take them all");
            } else {
                let at = |d: Option<u16>| d.and_then(|d| levels.iter().position(|l| *l == d));
                let default = at(start).unwrap_or(0);
                let shift = at(dpi(&table["shiftDpi"]))
                    .unwrap_or(usize::from(shift_now).min(levels.len() - 1));
                let names: Vec<String> = levels.iter().map(u16::to_string).collect();
                self.brought.push(format!(
                    "DPI steps {}, starting at {}",
                    names.join(", "),
                    levels[default]
                ));
                self.values.push(CapabilityValue::DpiStages {
                    default: default as u8,
                    shift: shift as u8,
                    stages: levels,
                });
            }
        } else if let Some(d) = dpi(&table["activeDpi"]).or(start) {
            if choices.is_some() && takes(&d) {
                self.brought.push(format!("DPI {d}"));
                self.values.push(CapabilityValue::Dpi(d));
                if levels.len() > 1 {
                    self.leave("DPI steps: AnyGear can only set one DPI on this mouse");
                }
            } else {
                self.leave("DPI: this mouse doesn't take it");
            }
        }
        if let Some(hz) =
            number(&settings["reportRate"]["value"]).and_then(|n| u16::try_from(n).ok())
        {
            let ok = caps.iter().any(|c| {
                matches!(c, CapabilityState::PollingRate { choices, .. } if choices.contains(&hz))
            });
            if ok {
                self.brought.push(format!("Polling rate {hz} Hz"));
                self.values.push(CapabilityValue::PollingRate(hz));
            } else {
                self.leave("Polling rate: this mouse doesn't take it");
            }
        }
    }

    fn wheel(&mut self, settings: &Value, caps: &[CapabilityState]) {
        let value = |k: &str| number(&settings[k]["value"]).unwrap_or(0);
        let range = caps.iter().find_map(|c| match c {
            CapabilityState::WheelRange { min, max, .. } => Some(*min..=*max),
            _ => None,
        });
        if let (Some(range), Ok(degrees)) = (range, u16::try_from(value("wheelAperture"))) {
            if range.contains(&degrees) {
                self.brought.push(format!("Steering range {degrees}°"));
                self.values.push(CapabilityValue::WheelRange(degrees));
            } else if degrees != 0 {
                self.leave("Steering range: this wheel doesn't take it");
            }
        }
        // What G HUB starts a wheel with; anything else was chosen.
        for (key, name, usual) in [
            ("wheelSensitivity", "Steering sensitivity", 50),
            ("wheelDamping", "Damping", 10),
        ] {
            if !settings[key].is_null() && value(key) != usual {
                self.leave(&format!("{name}: AnyGear can't change it"));
            }
        }
        if !settings["centerSpringStrength"].is_null() && value("centerSpringStrength") != 20 {
            self.leave(&format!(
                "Centring spring ({}%): it works differently here, so set it on the Steering tab",
                value("centerSpringStrength")
            ));
        }
    }

    fn pedals(&mut self, settings: &Value) {
        let changed = ["accelerator", "brake", "clutch"].iter().any(|p| {
            let s = &settings[format!("{p}Sensitivity")];
            !s.is_null() && number(&s["value"]).unwrap_or(0) != 50
        });
        if changed {
            self.leave("Pedal sensitivity: AnyGear can't change it");
        }
    }

    /// Steps and buttons live in the mouse's memory, and a single DPI works only without it, so
    /// the profile says which.
    fn memory(&mut self, caps: &[CapabilityState]) {
        if !caps
            .iter()
            .any(|c| matches!(c, CapabilityState::OnboardMemory { .. }))
        {
            return;
        }
        let saved = self.values.iter().any(|v| {
            matches!(
                v,
                CapabilityValue::DpiStages { .. } | CapabilityValue::MouseButton { .. }
            )
        });
        let single = self
            .values
            .iter()
            .any(|v| matches!(v, CapabilityValue::Dpi(_)));
        if saved || single {
            self.values.insert(0, CapabilityValue::OnboardMemory(saved));
        }
    }
}

/// What to call the profile: its own name, or for a default one the game's.
fn name(profile: &Value, app: Option<&Value>) -> String {
    let own = profile["name"]
        .as_str()
        .filter(|n| *n != "PROFILE_NAME_DEFAULT");
    let of = app
        .and_then(|a| a["name"].as_str())
        .map(|n| match n {
            "APPLICATION_NAME_DESKTOP" => "Desktop",
            n => n,
        })
        .unwrap_or("G HUB");
    let name = cut(own.unwrap_or(of));
    if name.is_empty() || name.eq_ignore_ascii_case(crate::profiles::ORIGINAL) {
        "G HUB".into()
    } else {
        name
    }
}

/// The program an application runs as. G HUB often has only the game's folder, which doesn't say.
fn program(app: &Value) -> Option<String> {
    let name = clean_app(app["applicationPath"].as_str()?)?;
    (name.ends_with(".exe") || name.ends_with(".app"))
        .then(|| name.strip_suffix(".app").unwrap_or(&name).to_string())
}

/// What a card does on a button.
fn action(card_id: &str, card: Option<&Value>) -> Act {
    if let Some(code) = card_id.strip_prefix(BUILT_IN) {
        return built_in(code);
    }
    let Some(card) = card else {
        return Act::AsItIs;
    };
    let m = &card["macro"];
    let named = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    match m["type"].as_str().unwrap_or_default() {
        "KEYSTROKE" => match keystroke(&m["keystroke"]) {
            Some((modifiers, key)) => allowed(ButtonAction::Key { modifiers, key }),
            None => Act::Left("a key AnyGear doesn't know".into()),
        },
        "MEDIA" => media(&named(&m["media"], "usage")),
        "AUDIO" if named(&m["audio"], "action") == "MUTE_SPEAKERS" => media("MUTE"),
        "SYSTEM" => match system(&named(&m["system"], "action")) {
            Some((modifiers, key)) => allowed(ButtonAction::Key { modifiers, key }),
            None => Act::Left("a Windows action AnyGear doesn't have".into()),
        },
        "SEQUENCE" => {
            let name = cut(card["name"].as_str().unwrap_or_default());
            let name = if name.is_empty() {
                "G HUB macro".into()
            } else {
                name
            };
            match sequence(name, m) {
                Ok(m) => Act::Play(m),
                Err(why) => Act::Left(why),
            }
        }
        "TEXT_BLOCK" => Act::Left("typing a block of text, which AnyGear doesn't do".into()),
        "APP" | "OPEN_FILE_FOLDER" | "OPEN_WEB_PAGE" | "QUICK_LAUNCH" => {
            Act::Left("opening something, which AnyGear doesn't do".into())
        }
        _ => Act::Left("an action only G HUB has".into()),
    }
}

fn allowed(action: ButtonAction) -> Act {
    if crate::logitech_onboard::action_allowed(action) {
        Act::Do(action)
    } else {
        Act::Left("a key AnyGear doesn't know".into())
    }
}

/// A simple action, spelled out in its id: a kind, then up to two details, as hex bytes.
fn built_in(code: &str) -> Act {
    let byte = |i: usize| {
        code.get(i * 2..i * 2 + 2)
            .and_then(|b| u8::from_str_radix(b, 16).ok())
    };
    let (Some(kind), Some(a), Some(b)) = (byte(0), byte(1), byte(2)) else {
        return Act::Left("an action AnyGear doesn't know".into());
    };
    match (kind, a) {
        (0x01, key) => allowed(ButtonAction::Key { modifiers: b, key }),
        (0x02, button @ 1..=5) => Act::Do(ButtonAction::Mouse { button }),
        (0x04, 1) => dpi(DpiAction::Up),
        (0x04, 2) => dpi(DpiAction::Down),
        (0x04, 3) => dpi(DpiAction::Shift),
        (0x04, 4) => dpi(DpiAction::Cycle),
        (0x04, 5) => dpi(DpiAction::Default),
        (0x04, _) => Act::Left("a mouse action AnyGear doesn't have".into()),
        (0x09, 5) => Act::Left("G-Shift, which AnyGear doesn't have".into()),
        // "Same as the first layer", and a wheel's buttons as the wheel sends them.
        (0x09, 7 | 8) => Act::AsItIs,
        _ => Act::Left("an action only G HUB has".into()),
    }
}

fn dpi(action: DpiAction) -> Act {
    Act::Do(ButtonAction::Dpi { action })
}

fn media(usage: &str) -> Act {
    let usage = match usage {
        "PLAY_PAUSE" => 0x00cd,
        "STOP" => 0x00b7,
        "NEXT_TRACK" => 0x00b5,
        "PREVIOUS_TRACK" => 0x00b6,
        "VOLUME_UP" => 0x00e9,
        "VOLUME_DOWN" => 0x00ea,
        "MUTE" => 0x00e2,
        _ => return Act::Left("a media key AnyGear doesn't have".into()),
    };
    allowed(ButtonAction::Media { usage })
}

const CTRL: u8 = 0x01;
const SHIFT: u8 = 0x02;
const ALT: u8 = 0x04;
const WIN: u8 = 0x08;

/// The Windows shortcut for one of G HUB's system actions: modifiers and a HID key.
fn system(action: &str) -> Option<(u8, u8)> {
    Some(match action {
        "CLOSE" => (ALT, 0x3d),                    // F4
        "COPY" => (CTRL, 0x06),                    // C
        "PASTE" => (CTRL, 0x19),                   // V
        "UNDO" => (CTRL, 0x1d),                    // Z
        "REDO" => (CTRL, 0x1c),                    // Y
        "DESKTOP" | "SHOW_DESKTOP" => (WIN, 0x07), // D
        "SCREEN_CAPTURE" => (WIN | SHIFT, 0x16),   // S
        "LOCK" => (WIN, 0x0f),                     // L
        _ => return None,
    })
}

/// A key with the modifiers held, which G HUB lists as the HID keys they are (0xE0 left Ctrl).
fn keystroke(v: &Value) -> Option<(u8, u8)> {
    let key = u8::try_from(number(&v["code"]).unwrap_or(0)).ok()?;
    let mut modifiers = 0u8;
    for m in list(&v["modifiers"]) {
        let m = number(m).filter(|m| (0xe0..=0xe7).contains(m))?;
        modifiers |= 1 << (m - 0xe0);
    }
    Some((modifiers, key))
}

/// A recorded macro. Anything in it AnyGear can't play leaves the whole macro out: half a macro
/// would do something else than what was recorded.
fn sequence(name: String, m: &Value) -> Result<Macro, String> {
    // Both spellings are in use.
    let s = if m["sequence"].is_null() {
        &m["sequences"]
    } else {
        &m["sequence"]
    };
    let on = |k: &str| s[k].as_bool().unwrap_or(false);
    let (part, repeat) = if on("useRepeatActions") {
        return Err("a macro that repeats while held, which AnyGear doesn't do".into());
    } else if on("useToggleActions") {
        ("toggleSequence", Repeat::Toggle)
    } else if on("useSimpleActions") {
        ("simpleSequence", Repeat::Once)
    } else {
        let more = ["heldSequence", "releaseSequence"]
            .iter()
            .any(|k| list(&s[*k]["components"]).next().is_some());
        if more {
            return Err(
                "a macro with parts for holding or letting go, which AnyGear doesn't do".into(),
            );
        }
        ("pressSequence", Repeat::Once)
    };
    let between = on("useDefaultDelay")
        .then(|| number(&s["defaultDelay"]))
        .flatten()
        .and_then(|ms| u32::try_from(ms).ok())
        .unwrap_or(0);
    const CANT: &str = "a macro with a step AnyGear can't play";
    let mut steps: Vec<Step> = Vec::new();
    for c in list(&s[part]["components"]) {
        if let Some(d) = c.get("delay") {
            let ms = number(&d["durationMs"]).unwrap_or(0);
            let ms = u32::try_from(ms).map_err(|_| CANT)?;
            if ms > 0 {
                steps.push(Step::Wait { ms });
            }
            continue;
        }
        if between > 0 && !matches!(steps.last(), None | Some(Step::Wait { .. })) {
            steps.push(Step::Wait { ms: between });
        }
        if let Some(k) = c.get("keyboard") {
            let key = number(&k["hidUsage"])
                .and_then(|k| u8::try_from(k).ok())
                .ok_or(CANT)?;
            steps.push(if k["isDown"].as_bool().unwrap_or(false) {
                Step::KeyDown { key }
            } else {
                Step::KeyUp { key }
            });
        } else if let Some(k) = c.get("keystroke") {
            let (modifiers, key) = keystroke(k).ok_or(CANT)?;
            let mut keys: Vec<u8> = (0..8)
                .filter(|i| modifiers & (1 << i) != 0)
                .map(|i| 0xe0 + i)
                .collect();
            keys.extend((key != 0).then_some(key));
            steps.extend(keys.iter().map(|&key| Step::KeyDown { key }));
            steps.extend(keys.iter().rev().map(|&key| Step::KeyUp { key }));
        } else {
            return Err(CANT.into());
        }
    }
    if steps.is_empty() {
        return Err("an empty macro".into());
    }
    if repeat == Repeat::Toggle
        && !steps
            .iter()
            .any(|s| matches!(s, Step::Wait { ms } if *ms >= 10))
    {
        steps.push(Step::Wait { ms: REPEAT_WAIT });
    }
    let m = Macro {
        name,
        trigger: None,
        repeat,
        steps,
    };
    macros::check(&m).map_err(|_| CANT)?;
    Ok(m)
}

/// Shares out the twelve trigger keys and names, around the macros AnyGear already has.
struct Triggers {
    macros: Vec<Macro>,
}

impl Triggers {
    fn new(kept: &[Macro]) -> Self {
        Self {
            macros: kept.to_vec(),
        }
    }

    /// The macro with a key to play it and a name of its own; the one that is already there when
    /// it does the same. `None` when every key is taken.
    fn give(&mut self, m: Macro) -> Option<Macro> {
        if let Some(same) = self
            .macros
            .iter()
            .find(|k| k.trigger.is_some() && k.repeat == m.repeat && k.steps == m.steps)
        {
            return Some(same.clone());
        }
        let trigger = (macros::F13..=macros::F24)
            .find(|t| !self.macros.iter().any(|k| k.trigger == Some(*t)))?;
        let taken = |n: &str| self.macros.iter().any(|k| k.name == n);
        let name = (1..)
            .map(|n| match n {
                1 => m.name.clone(),
                n => {
                    let end = format!(" ({n})");
                    let room = MAX_NAME - end.len();
                    format!("{}{end}", m.name.chars().take(room).collect::<String>())
                }
            })
            .find(|n| !taken(n))?;
        let m = Macro {
            name,
            trigger: Some(trigger),
            ..m
        };
        self.macros.push(m.clone());
        Some(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::MouseButton;
    use serde_json::json;

    const MOUSE: &str = "logitech-g-pro-x-superlight";

    fn mouse() -> Vec<CapabilityState> {
        let names = ["Left", "Right", "Middle", "Back", "Forward"];
        vec![
            CapabilityState::Dpi {
                value: 800,
                choices: (100..=25600).step_by(50).collect(),
                changeable: false,
            },
            CapabilityState::PollingRate {
                hz: Some(1000),
                choices: vec![125, 250, 500, 1000],
                changeable: true,
            },
            CapabilityState::OnboardMemory { enabled: false },
            CapabilityState::DpiStages {
                stages: vec![800],
                default: 0,
                shift: 0,
                min: 100,
                max: 25600,
                step: 50,
                choices: Vec::new(),
                fixed: false,
            },
            CapabilityState::MouseButtons {
                buttons: (1..=5)
                    .map(|button| MouseButton {
                        name: names[usize::from(button) - 1].into(),
                        action: ButtonAction::Mouse { button },
                    })
                    .collect(),
            },
        ]
    }

    fn built(code: &str) -> String {
        format!("{BUILT_IN}{code}")
    }

    /// Made up, in the shape G HUB writes.
    fn file(assignments: Value, cards: Value) -> String {
        json!({
            "profiles": { "profiles": [{
                "id": "p1", "applicationId": "a1", "name": "PROFILE_NAME_DEFAULT",
                "activeForApplication": true, "assignments": assignments,
            }]},
            "cards": { "cards": cards },
            "applications": { "applications": [{
                "applicationId": "a1", "name": "Some Game",
                "applicationPath": "C:\\Games\\Some Game\\Game.exe",
            }]},
        })
        .to_string()
    }

    fn at(slot: &str, card: &str) -> Value {
        json!({ "slotId": format!("proxwirelessmouse_{slot}"), "cardId": card })
    }

    fn only(json: &str) -> Converted {
        let mut all = convert(json, MOUSE, &mouse(), &[], None).unwrap();
        assert_eq!(all.len(), 1);
        all.remove(0)
    }

    fn recorded(part: Value) -> Value {
        json!({ "id": "m1", "attribute": "MACRO_PLAYBACK", "name": "Combo",
                "macro": { "type": "SEQUENCE", "sequence": part } })
    }

    fn press_a() -> Value {
        json!({ "components": [
            { "keyboard": { "hidUsage": 4, "isDown": true, "displayName": "A" } },
            { "delay": { "durationMs": 30 } },
            { "keyboard": { "hidUsage": 4, "displayName": "A" } },
        ]})
    }

    #[test]
    fn names_are_known_for_real_definitions_only() {
        for line in SLOTS.lines().filter(|l| !l.starts_with('#')) {
            let (id, _) = line.split_once('\t').unwrap();
            assert!(definitions::by_id(id).is_some(), "{id}");
        }
        assert_eq!(slot_names("logitech-g29"), ["g29"]);
        assert!(slot_names("atk-rs7-air").is_empty());
    }

    #[test]
    fn a_mouse_profile_comes_over() {
        let json = file(
            json!([
                at("mouse_settings", "dpi"),
                at("g1_m1", &built("020100000000")),
                at("g4_m1", &built("010606000000")),
                at("g5_m1", "cut"),
                at("g5_m1_shifted", &built("090700000000")),
                { "slotId": "g29_g1_m1", "cardId": built("090800000000") },
            ]),
            json!([
                { "id": "dpi", "attribute": "MOUSE_SETTINGS", "mouseSettings": {
                    "dpiTable": { "levels": [400, 800, 1600], "defaultDpi": 800, "activeDpi": 1600, "shiftDpi": 400 },
                    "reportRate": { "value": 500 } } },
                { "id": "cut", "attribute": "MACRO_PLAYBACK", "name": "Cut",
                  "macro": { "type": "KEYSTROKE", "keystroke": { "code": 27, "modifiers": [224] } } },
            ]),
        );
        let p = only(&json);
        assert_eq!(p.name, "Some Game");
        assert_eq!(p.app.as_deref(), Some("game.exe"));
        assert_eq!(p.left, Vec::<String>::new());
        let button = |button, action| CapabilityValue::MouseButton { button, action };
        assert_eq!(
            p.values,
            vec![
                CapabilityValue::OnboardMemory(true),
                CapabilityValue::DpiStages {
                    stages: vec![400, 800, 1600],
                    default: 1,
                    shift: 0
                },
                CapabilityValue::PollingRate(500),
                button(0, ButtonAction::Mouse { button: 1 }),
                button(
                    3,
                    ButtonAction::Key {
                        modifiers: 6,
                        key: 6
                    }
                ),
                button(
                    4,
                    ButtonAction::Key {
                        modifiers: 1,
                        key: 27
                    }
                ),
            ]
        );
    }

    #[test]
    fn the_button_that_clicks_left_is_set_first() {
        let p = only(&file(
            json!([
                at("g1_m1", &built("020200000000")),
                at("g2_m1", &built("020100000000")),
            ]),
            json!([]),
        ));
        assert_eq!(
            p.values[1],
            CapabilityValue::MouseButton {
                button: 1,
                action: ButtonAction::Mouse { button: 1 }
            }
        );
    }

    #[test]
    fn a_macro_gets_a_key_the_button_sends() {
        let json = file(
            json!([at("g4_m1", "m1"), at("g5_m1", "m1")]),
            json!([recorded(
                json!({ "useSimpleActions": true, "simpleSequence": press_a() })
            )]),
        );
        let taken = Macro {
            name: "Combo".into(),
            trigger: Some(macros::F13),
            repeat: Repeat::Once,
            steps: vec![Step::KeyDown { key: 5 }],
        };
        let p = convert(&json, MOUSE, &mouse(), std::slice::from_ref(&taken), None)
            .unwrap()
            .remove(0);
        assert_eq!(p.macros.len(), 1, "one macro for both buttons");
        assert_eq!(p.macros[0].name, "Combo (2)");
        assert_eq!(
            p.macros[0].steps,
            vec![
                Step::KeyDown { key: 4 },
                Step::Wait { ms: 30 },
                Step::KeyUp { key: 4 }
            ]
        );
        let key = ButtonAction::Key {
            modifiers: 0,
            key: macros::F13 + 1,
        };
        assert_eq!(
            p.values[1..],
            [3, 4].map(|button| CapabilityValue::MouseButton {
                button,
                action: key
            })
        );
        // Importing again finds the macro that is already there.
        let again = convert(&json, MOUSE, &mouse(), &p.macros, None).unwrap();
        assert_eq!(again[0].macros, p.macros);
    }

    #[test]
    fn a_repeating_macro_always_waits_and_default_delays_are_kept() {
        let quick = json!({ "components": [
            { "keyboard": { "hidUsage": 4, "isDown": true } }, { "keyboard": { "hidUsage": 4 } },
        ]});
        let m = sequence(
            "x".into(),
            &json!({ "sequence": { "useToggleActions": true, "toggleSequence": quick } }),
        )
        .unwrap();
        assert_eq!(m.repeat, Repeat::Toggle);
        assert_eq!(m.steps.last(), Some(&Step::Wait { ms: REPEAT_WAIT }));
        let m = sequence(
            "x".into(),
            &json!({ "sequence": { "useSimpleActions": true, "useDefaultDelay": true,
                                   "defaultDelay": 25, "simpleSequence": quick } }),
        )
        .unwrap();
        assert_eq!(m.steps[1], Step::Wait { ms: 25 });
    }

    #[test]
    fn what_cant_come_over_is_said() {
        let held = json!({ "useRepeatActions": true, "heldSequence": press_a() });
        let p = only(&file(
            json!([
                at("g4_m1", "m1"),
                at("g5_m1", &built("090500000000")),
                at("g8_m1", &built("020100000000")),
                at("g4_m1_shifted", &built("020100000000")),
            ]),
            json!([recorded(held)]),
        ));
        assert!(p.values.is_empty() && p.macros.is_empty() && p.brought.is_empty());
        assert_eq!(p.left.len(), 4, "{:?}", p.left);
        assert!(p.left[0].starts_with("Back: a macro that repeats while held"));
    }

    #[test]
    fn a_wheels_range_comes_over_and_its_usual_settings_arent_mentioned() {
        let settings = json!({
            "centerSpringStrength": { "value": 20 }, "torqueLimit": {},
            "wheelAperture": { "value": 540 }, "wheelDamping": { "value": 10 },
            "wheelSensitivity": { "value": 50 },
        });
        let json = file(
            json!([{ "slotId": "g29_wheel_settings", "cardId": "w" },
                   { "slotId": "g29_g1_m1", "cardId": built("090800000000") }]),
            json!([{ "id": "w", "attribute": "WHEEL_SETTINGS", "wheelSettings": settings }]),
        );
        let caps = [CapabilityState::WheelRange {
            degrees: None,
            min: 40,
            max: 900,
        }];
        let p = convert(&json, "logitech-g29", &caps, &[], None).unwrap();
        assert_eq!(p[0].values, vec![CapabilityValue::WheelRange(540)]);
        assert!(p[0].left.is_empty());
        // The same file has nothing for the mouse.
        assert!(convert(&json, MOUSE, &mouse(), &[], None)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn profiles_are_chosen_by_id_and_other_files_refused() {
        let json = file(json!([at("g1_m1", &built("020100000000"))]), json!([]));
        let none = convert(&json, MOUSE, &mouse(), &[], Some(&["other".into()])).unwrap();
        assert!(none.is_empty());
        for bad in ["", "{}", "[1]", "{\"profiles\":{\"profiles\":3}}"] {
            assert!(convert(bad, MOUSE, &mouse(), &[], None).is_err());
        }
    }

    #[test]
    fn a_folder_is_not_a_program() {
        assert_eq!(
            program(&json!({ "applicationPath": "C:\\Games\\Thing" })),
            None
        );
        assert_eq!(
            program(&json!({ "applicationPath": "/Applications/Thing.app" })).as_deref(),
            Some("thing")
        );
    }
}
