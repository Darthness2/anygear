//! Software macros: a recorded list of key presses, mouse clicks and waits that the background
//! service plays back when a trigger key arrives.
//!
//! A macro is bound to a device by giving one of its buttons or keys a spare key, F13 to F24,
//! which no keyboard has. The service catches that key (so apps never see it) and plays the
//! macro. That way any device that can remap itself (Logitech mice, Razer, VIA and ATK
//! keyboards) runs macros without a driver or administrator rights.
//!
//! Macros are kept in `macros.json` next to `settings.json`. They hold only what someone put in
//! them and never leave the computer.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::store;

pub const FORMAT: u32 = 1;
pub const MAX_MACROS: usize = 50;
pub const MAX_STEPS: usize = 500;
/// The longest single wait, in milliseconds.
pub const MAX_WAIT: u32 = 60_000;
const MAX_NAME: usize = 40;

/// F13, the first trigger key (a HID keyboard usage).
pub const F13: u8 = 0x68;
/// F24, the last.
pub const F24: u8 = 0x73;

/// One thing a macro does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Step {
    /// Presses a key (a HID keyboard usage: 0x04 A to 0x73 F24, 0xE0 to 0xE7 modifiers).
    KeyDown {
        key: u8,
    },
    KeyUp {
        key: u8,
    },
    /// Presses a mouse button: 1 left, 2 right, 3 middle, 4 back, 5 forward.
    MouseDown {
        button: u8,
    },
    MouseUp {
        button: u8,
    },
    /// Waits, in milliseconds.
    Wait {
        ms: u32,
    },
}

/// What pressing the trigger again does while the macro plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    /// Plays once; pressing the trigger again while it plays stops it.
    #[default]
    Once,
    /// Plays over and over until the trigger is pressed again.
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    /// The key that plays it, F13 to F24; `None` until one is picked.
    #[serde(default)]
    pub trigger: Option<u8>,
    #[serde(default)]
    pub repeat: Repeat,
    pub steps: Vec<Step>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct MacroFile {
    #[serde(default = "format")]
    format: u32,
    #[serde(default)]
    macros: Vec<Macro>,
}

fn format() -> u32 {
    FORMAT
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

/// Keys a macro may press: letters, numbers, symbols, F1 to F12, navigation, the keypad and the
/// modifiers. Not power or system keys, and not the trigger keys, so a macro can't set off
/// another.
pub fn key_allowed(key: u8) -> bool {
    (0x04..=0x65).contains(&key) || (0xe0..=0xe7).contains(&key)
}

pub fn is_trigger(key: u8) -> bool {
    (F13..=F24).contains(&key)
}

/// Checks a macro before it is kept or played; the message is for people.
pub fn check(m: &Macro) -> Result<(), String> {
    let name = m.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err("Give the macro a name of up to 40 characters.".into());
    }
    if m.trigger.is_some_and(|t| !is_trigger(t)) {
        return Err("A macro is played by a key from F13 to F24.".into());
    }
    if m.steps.is_empty() {
        return Err("The macro is empty. Record something first.".into());
    }
    if m.steps.len() > MAX_STEPS {
        return Err("That macro is too long: 500 steps at most.".into());
    }
    for step in &m.steps {
        let ok = match *step {
            Step::KeyDown { key } | Step::KeyUp { key } => key_allowed(key),
            Step::MouseDown { button } | Step::MouseUp { button } => (1..=5).contains(&button),
            Step::Wait { ms } => ms <= MAX_WAIT,
        };
        if !ok {
            return Err("The macro has a step AnyGear can't play.".into());
        }
    }
    if m.repeat == Repeat::Toggle
        && !m
            .steps
            .iter()
            .any(|s| matches!(s, Step::Wait { ms } if *ms >= 10))
    {
        return Err(
            "A macro that repeats needs a wait in it, so it can't flood the computer.".into(),
        );
    }
    Ok(())
}

pub struct Macros {
    path: PathBuf,
    changing: std::sync::Mutex<()>,
}

impl Macros {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            changing: std::sync::Mutex::new(()),
        }
    }

    /// `macros.json` next to `settings.json`.
    pub fn default_path() -> Option<PathBuf> {
        Some(store::default_path()?.parent()?.join("macros.json"))
    }

    fn load(&self) -> MacroFile {
        crate::files::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn store(&self, file: &MacroFile) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            crate::files::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(file).map_err(io::Error::other)?;
        let tmp = self.path.with_extension("json.tmp");
        crate::files::write(&tmp, &text)?;
        crate::files::rename(&tmp, &self.path)
    }

    fn hold(&self) -> std::sync::MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Every macro, by name.
    pub fn list(&self) -> Vec<Macro> {
        let mut macros = self.load().macros;
        macros.sort_by_key(|m| m.name.to_lowercase());
        macros
    }

    /// The macro played by `trigger`.
    pub fn for_trigger(&self, trigger: u8) -> Option<Macro> {
        self.load()
            .macros
            .into_iter()
            .find(|m| m.trigger == Some(trigger))
    }

    /// The trigger keys in use, as bits: bit 0 is F13.
    pub fn triggers(&self) -> u16 {
        self.load()
            .macros
            .iter()
            .filter_map(|m| m.trigger)
            .fold(0, |bits, t| bits | 1 << (t - F13))
    }

    /// Keeps a macro, replacing the one called `replaces` (or one of the same name). A trigger
    /// another macro had moves to this one.
    pub fn save(&self, m: Macro, replaces: Option<&str>) -> io::Result<Vec<Macro>> {
        check(&m).map_err(invalid)?;
        let _hold = self.hold();
        let name = m.name.trim().to_string();
        let mut file = self.load();
        let old = replaces.unwrap_or(&name);
        if old != name && file.macros.iter().any(|x| x.name == name) {
            return Err(invalid("Another macro already has that name."));
        }
        file.macros.retain(|x| x.name != old && x.name != name);
        if file.macros.len() >= MAX_MACROS {
            return Err(invalid("There are already 50 macros. Delete one first."));
        }
        if let Some(t) = m.trigger {
            for other in &mut file.macros {
                if other.trigger == Some(t) {
                    other.trigger = None;
                }
            }
        }
        file.format = FORMAT;
        file.macros.push(Macro { name, ..m });
        self.store(&file)?;
        Ok(self.list())
    }

    pub fn delete(&self, name: &str) -> io::Result<Vec<Macro>> {
        let _hold = self.hold();
        let mut file = self.load();
        let before = file.macros.len();
        file.macros.retain(|m| m.name != name);
        if file.macros.len() == before {
            return Err(invalid("That macro doesn't exist."));
        }
        self.store(&file)?;
        Ok(self.list())
    }

    pub fn get(&self, name: &str) -> Option<Macro> {
        self.load().macros.into_iter().find(|m| m.name == name)
    }
}

/// Presses and releases keys and buttons for real. Each OS has its own; tests record.
pub trait Injector {
    fn key(&mut self, key: u8, down: bool) -> Result<(), String>;
    fn button(&mut self, button: u8, down: bool) -> Result<(), String>;
}

/// Plays a macro once, or over and over for `Repeat::Toggle`, until `stop` is set. Whatever it
/// pressed is released at the end, even when it stops early or a step fails, so a key is never
/// left held down.
pub fn play(
    m: &Macro,
    out: &mut dyn Injector,
    stop: &AtomicBool,
    sleep: &dyn Fn(Duration),
) -> Result<(), String> {
    check(m)?;
    let mut keys: Vec<u8> = Vec::new();
    let mut buttons: Vec<u8> = Vec::new();
    let mut result = Ok(());
    'play: loop {
        for step in &m.steps {
            if stop.load(Ordering::Relaxed) {
                break 'play;
            }
            let done = match *step {
                Step::KeyDown { key } => out.key(key, true).map(|()| {
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }),
                Step::KeyUp { key } => out.key(key, false).map(|()| keys.retain(|k| *k != key)),
                Step::MouseDown { button } => out.button(button, true).map(|()| {
                    if !buttons.contains(&button) {
                        buttons.push(button);
                    }
                }),
                Step::MouseUp { button } => out
                    .button(button, false)
                    .map(|()| buttons.retain(|b| *b != button)),
                Step::Wait { ms } => {
                    // Short slices, so stopping is quick even in a long wait.
                    let mut left = ms;
                    while left > 0 && !stop.load(Ordering::Relaxed) {
                        let slice = left.min(50);
                        sleep(Duration::from_millis(u64::from(slice)));
                        left -= slice;
                    }
                    Ok(())
                }
            };
            if let Err(e) = done {
                result = Err(e);
                break 'play;
            }
        }
        if m.repeat == Repeat::Once {
            break;
        }
    }
    for key in keys.into_iter().rev() {
        let _ = out.key(key, false);
    }
    for button in buttons.into_iter().rev() {
        let _ = out.button(button, false);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Record(Vec<String>);

    impl Injector for Record {
        fn key(&mut self, key: u8, down: bool) -> Result<(), String> {
            self.0
                .push(format!("k{key:x}{}", if down { "v" } else { "^" }));
            Ok(())
        }
        fn button(&mut self, button: u8, down: bool) -> Result<(), String> {
            self.0
                .push(format!("b{button}{}", if down { "v" } else { "^" }));
            Ok(())
        }
    }

    fn mac(steps: Vec<Step>) -> Macro {
        Macro {
            name: "Test".into(),
            trigger: Some(F13),
            repeat: Repeat::Once,
            steps,
        }
    }

    fn temp(name: &str) -> Macros {
        let path = std::env::temp_dir().join(format!(
            "anygear-macros-{name}-{}/macros.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Macros::new(path)
    }

    #[test]
    fn plays_steps_and_releases_what_is_still_held() {
        let m = mac(vec![
            Step::KeyDown { key: 0xe0 },
            Step::KeyDown { key: 0x06 },
            Step::KeyUp { key: 0x06 },
            Step::MouseDown { button: 1 },
            Step::Wait { ms: 120 },
        ]);
        let mut r = Record::default();
        let waited = std::cell::Cell::new(0u128);
        play(&m, &mut r, &AtomicBool::new(false), &|d| {
            waited.set(waited.get() + d.as_millis())
        })
        .unwrap();
        assert_eq!(r.0, ["ke0v", "k6v", "k6^", "b1v", "ke0^", "b1^"]);
        assert_eq!(waited.get(), 120);
    }

    #[test]
    fn a_stopped_macro_stops_and_lets_go() {
        let m = Macro {
            repeat: Repeat::Toggle,
            ..mac(vec![Step::KeyDown { key: 0x04 }, Step::Wait { ms: 100 }])
        };
        let stop = AtomicBool::new(false);
        let mut r = Record::default();
        let count = std::cell::Cell::new(0);
        play(&m, &mut r, &stop, &|_| {
            count.set(count.get() + 1);
            if count.get() == 5 {
                stop.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert_eq!(r.0.last().map(String::as_str), Some("k4^"));
        assert_eq!(r.0.iter().filter(|s| *s == "k4^").count(), 1);
    }

    #[test]
    fn refuses_what_it_cant_play() {
        assert!(check(&mac(vec![])).is_err());
        assert!(
            check(&mac(vec![Step::KeyDown { key: 0x66 }])).is_err(),
            "power key"
        );
        assert!(check(&mac(vec![Step::MouseDown { button: 9 }])).is_err());
        assert!(check(&Macro {
            trigger: Some(0x3a),
            ..mac(vec![Step::KeyDown { key: 4 }])
        })
        .is_err());
        let flood = Macro {
            repeat: Repeat::Toggle,
            ..mac(vec![Step::KeyDown { key: 4 }, Step::KeyUp { key: 4 }])
        };
        assert!(check(&flood).unwrap_err().contains("wait"));
    }

    #[test]
    fn keeps_renames_and_moves_triggers() {
        let s = temp("crud");
        s.save(mac(vec![Step::KeyDown { key: 4 }]), None).unwrap();
        assert_eq!(s.triggers(), 1);
        let other = Macro {
            name: "Other".into(),
            ..mac(vec![Step::KeyDown { key: 5 }])
        };
        let list = s.save(other, None).unwrap();
        // F13 moved to Other.
        assert_eq!(list.iter().filter(|m| m.trigger.is_some()).count(), 1);
        assert_eq!(s.for_trigger(F13).unwrap().name, "Other");
        let renamed = Macro {
            name: "Renamed".into(),
            trigger: Some(F24),
            ..mac(vec![Step::KeyDown { key: 4 }])
        };
        let list = s.save(renamed, Some("Test")).unwrap();
        assert_eq!(
            list.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["Other", "Renamed"]
        );
        assert_eq!(s.triggers(), 1 | 1 << 11);
        assert!(s
            .save(mac(vec![Step::KeyDown { key: 4 }]), Some("Other"))
            .is_ok());
        s.delete("Test").unwrap();
        assert!(s.delete("Test").is_err());
    }
}
