//! Profiles: named sets of settings for one device, kept as files in the user's config
//! directory, plus the "Original" snapshot the service takes before it first changes a device.
//!
//! A profile is a list of ordinary changes (`CapabilityValue`s), so applying one goes through
//! the same definition gate as any other change. Profiles never hold serial numbers or anything
//! that identifies a particular unit: only the vendor and product the settings were made for.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::capability::{
    ButtonAction, CapabilityState, CapabilityValue, KeyCode, KeyColor, KeyPair, KeyPos, PairMode,
};
use crate::store;

pub const FORMAT: u32 = 1;
/// The profile holding how a device was before AnyGear first changed it.
pub const ORIGINAL: &str = "Original";
/// More than anyone needs; keeps a damaged or hostile import from filling the disk.
pub const MAX_PROFILES: usize = 50;
const MAX_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub format: u32,
    pub name: String,
    /// The device it was made for, "vvvv:pppp".
    pub device: String,
    /// Seconds since 1970.
    pub saved_at: u64,
    pub values: Vec<CapabilityValue>,
}

/// A profile as the app lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileInfo {
    pub name: String,
    pub saved_at: u64,
    /// The snapshot taken before AnyGear first changed the device.
    pub original: bool,
}

/// A device's profiles, with the one last saved or applied.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileList {
    pub profiles: Vec<ProfileInfo>,
    pub active: Option<String>,
    /// Something was changed since the active profile was saved or applied.
    pub changed: bool,
    /// Apps that switch the device to a profile when they come to the front.
    #[serde(default)]
    pub apps: Vec<AppLink>,
    /// The profile to go back to when an app without a link comes to the front; `None` keeps
    /// whatever is on the device.
    #[serde(default)]
    pub fallback: Option<String>,
}

/// One app and the profile it switches a device to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppLink {
    /// The app's program name, as `clean_app` gives it ("game.exe", "Safari").
    pub app: String,
    pub profile: String,
}

/// More links than anyone needs on one device.
pub const MAX_APP_LINKS: usize = 100;
const MAX_APP: usize = 100;

/// An app name as links keep it: the program's file name only, trimmed, compared without
/// case. `None` when it can't be used.
pub fn clean_app(app: &str) -> Option<String> {
    let name = app.trim();
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    let ok =
        !name.is_empty() && name.chars().count() <= MAX_APP && !name.chars().any(char::is_control);
    ok.then(|| name.to_lowercase())
}

/// The profile a device should switch to when `app` comes to the front: its link, else the
/// fallback; `None` leaves the device as it is.
pub fn pick<'a>(apps: &'a [AppLink], fallback: Option<&'a str>, app: &str) -> Option<&'a str> {
    let app = clean_app(app)?;
    apps.iter()
        .find(|l| l.app == app)
        .map(|l| l.profile.as_str())
        .or(fallback)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DeviceFile {
    #[serde(default)]
    active: Option<String>,
    #[serde(default)]
    changed: bool,
    #[serde(default)]
    profiles: Vec<Profile>,
    /// App name (as `clean_app` gives it) to profile name.
    #[serde(default)]
    apps: BTreeMap<String, String>,
    #[serde(default)]
    fallback: Option<String>,
}

/// Where profiles live: next to `settings.json`.
pub fn default_dir() -> Option<PathBuf> {
    Some(store::default_path()?.parent()?.join("profiles"))
}

pub fn now() -> u64 {
    crate::clock::unix_secs()
}

/// A name people can give a profile, trimmed; `None` when it can't be used.
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    let ok = !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && !name.chars().any(char::is_control)
        && !name.eq_ignore_ascii_case(ORIGINAL);
    ok.then(|| name.to_string())
}

pub struct Profiles {
    dir: PathBuf,
    /// One change to a device's file at a time: each reads the file, changes it and writes it
    /// back, and the service handles requests in parallel.
    changing: std::sync::Mutex<()>,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

/// Why `clean_name` refused a name, in words for people.
fn bad_name(name: &str) -> io::Error {
    let name = name.trim();
    invalid(if name.is_empty() {
        "Give the profile a name."
    } else if name.eq_ignore_ascii_case(ORIGINAL) {
        "Original is kept for how the device was before AnyGear. Choose another name."
    } else if name.chars().count() > MAX_NAME {
        "That name is too long: 40 characters at most."
    } else {
        "That name can't be used."
    })
}

impl Profiles {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
            changing: std::sync::Mutex::new(()),
        }
    }

    fn path(&self, device: &str, original: bool) -> PathBuf {
        let base = device.replace(':', "-");
        self.dir.join(if original {
            format!("{base}.original.json")
        } else {
            format!("{base}.json")
        })
    }

    fn load(&self, device: &str) -> DeviceFile {
        // A missing or damaged file means no profiles yet; never fail a device over it.
        crate::files::read_to_string(&self.path(device, false))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// The device's file, to change it. A file that exists but can't be read is moved aside to
    /// `<name>.damaged.json` first, so a change never silently wipes the profiles in it.
    fn hold(&self) -> std::sync::MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn load_for_change(&self, device: &str) -> io::Result<DeviceFile> {
        let path = self.path(device, false);
        match crate::files::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(file) => Ok(file),
                Err(_) => {
                    crate::files::rename(&path, &path.with_extension("damaged.json"))?;
                    Ok(DeviceFile::default())
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DeviceFile::default()),
            Err(e) => Err(e),
        }
    }

    fn write(&self, path: &Path, value: &impl Serialize) -> io::Result<()> {
        crate::files::create_dir_all(&self.dir)?;
        let text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
        // Write then rename, so a crash never leaves a half-written file.
        let tmp = path.with_extension("json.tmp");
        crate::files::write(&tmp, &text)?;
        crate::files::rename(&tmp, path)
    }

    fn store(&self, device: &str, file: &DeviceFile) -> io::Result<()> {
        self.write(&self.path(device, false), file)
    }

    pub fn original(&self, device: &str) -> Option<Profile> {
        crate::files::read_to_string(&self.path(device, true))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
    }

    /// Keeps `profile` as the device's original, unless it already has one.
    pub fn keep_original(&self, profile: &Profile) -> io::Result<bool> {
        let _hold = self.hold();
        let mut p = profile.clone();
        if let Some(mut kept) = self.original(&profile.device) {
            // Settings AnyGear learnt to change after it kept this one, or of a part that wasn't
            // plugged in then: it hasn't touched them yet, so how they are now is the original.
            let missing: Vec<CapabilityValue> =
                p.values.into_iter().filter(|v| lacks(&kept, v)).collect();
            if missing.is_empty() {
                return Ok(false);
            }
            kept.values.extend(missing);
            p = kept;
        }
        p.name = ORIGINAL.to_string();
        self.write(&self.path(&profile.device, true), &p)?;
        Ok(true)
    }

    pub fn list(&self, device: &str) -> ProfileList {
        let file = self.load(device);
        let mut profiles: Vec<ProfileInfo> = self
            .original(device)
            .map(|p| ProfileInfo {
                name: ORIGINAL.to_string(),
                saved_at: p.saved_at,
                original: true,
            })
            .into_iter()
            .collect();
        let mut own: Vec<ProfileInfo> = file
            .profiles
            .iter()
            .map(|p| ProfileInfo {
                name: p.name.clone(),
                saved_at: p.saved_at,
                original: false,
            })
            .collect();
        own.sort_by_key(|p| p.name.to_lowercase());
        profiles.extend(own);
        ProfileList {
            profiles,
            active: file.active,
            changed: file.changed,
            apps: file
                .apps
                .into_iter()
                .map(|(app, profile)| AppLink { app, profile })
                .collect(),
            fallback: file.fallback,
        }
    }

    /// Whether `name` is one of the device's profiles, the original included.
    fn exists(&self, device: &str, file: &DeviceFile, name: &str) -> bool {
        if name == ORIGINAL {
            self.original(device).is_some()
        } else {
            file.profiles.iter().any(|p| p.name == name)
        }
    }

    /// Makes `app` switch the device to `profile` when it comes to the front.
    pub fn link_app(&self, device: &str, app: &str, profile: &str) -> io::Result<()> {
        let _hold = self.hold();
        let app = clean_app(app).ok_or_else(|| invalid("That app name can't be used."))?;
        let mut file = self.load_for_change(device)?;
        if !self.exists(device, &file, profile) {
            return Err(invalid("That profile doesn't exist."));
        }
        if !file.apps.contains_key(&app) && file.apps.len() >= MAX_APP_LINKS {
            return Err(invalid(
                "This device already switches for 100 apps. Remove one first.",
            ));
        }
        file.apps.insert(app, profile.to_string());
        self.store(device, &file)
    }

    pub fn unlink_app(&self, device: &str, app: &str) -> io::Result<()> {
        let _hold = self.hold();
        let app = clean_app(app).unwrap_or_default();
        let mut file = self.load_for_change(device)?;
        if file.apps.remove(&app).is_none() {
            return Err(invalid("That app isn't linked to a profile."));
        }
        self.store(device, &file)
    }

    /// The profile for apps without a link; `None` (or an empty name) leaves the device as it is.
    pub fn set_fallback(&self, device: &str, profile: Option<&str>) -> io::Result<()> {
        let _hold = self.hold();
        let mut file = self.load_for_change(device)?;
        let profile = profile.filter(|p| !p.is_empty());
        if let Some(name) = profile {
            if !self.exists(device, &file, name) {
                return Err(invalid("That profile doesn't exist."));
            }
        }
        file.fallback = profile.map(str::to_string);
        self.store(device, &file)
    }

    /// The devices ("vvvv:pppp") that switch profiles for some app, or have a fallback.
    pub fn switching_devices(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut devices: Vec<String> = entries
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|name| {
                let base = name.strip_suffix(".json")?;
                // "046d-c539.json", not ".original.json" or ".damaged.json".
                (base.len() == 9 && base.as_bytes()[4] == b'-').then(|| base.replace('-', ":"))
            })
            .filter(|device| {
                let file = self.load(device);
                !file.apps.is_empty() || file.fallback.is_some()
            })
            .collect();
        devices.sort();
        devices
    }

    pub fn get(&self, device: &str, name: &str) -> Option<Profile> {
        if name == ORIGINAL {
            return self.original(device);
        }
        self.load(device)
            .profiles
            .into_iter()
            .find(|p| p.name == name)
    }

    /// Saves a profile, replacing one of the same name; `activate` makes it the one the device
    /// now matches (saving, not importing).
    pub fn save(&self, profile: Profile, activate: bool) -> io::Result<()> {
        let _hold = self.hold();
        let name = clean_name(&profile.name).ok_or_else(|| bad_name(&profile.name))?;
        let mut file = self.load_for_change(&profile.device)?;
        file.profiles.retain(|p| p.name != name);
        if file.profiles.len() >= MAX_PROFILES {
            return Err(invalid(
                "This device already has 50 profiles. Delete one first.",
            ));
        }
        let device = profile.device.clone();
        file.profiles.push(Profile {
            name: name.clone(),
            ..profile
        });
        if activate {
            file.active = Some(name);
            file.changed = false;
        }
        self.store(&device, &file)
    }

    /// A free name based on `name`: "Gaming", then "Gaming (2)" and so on.
    pub fn free_name(&self, device: &str, name: &str) -> String {
        let taken: Vec<String> = self
            .list(device)
            .profiles
            .into_iter()
            .map(|p| p.name)
            .collect();
        let base = clean_name(name).unwrap_or_else(|| "Imported".to_string());
        if !taken.contains(&base) {
            return base;
        }
        (2..)
            .map(|n| {
                let suffix = format!(" ({n})");
                let room = MAX_NAME - suffix.len();
                format!("{}{suffix}", base.chars().take(room).collect::<String>())
            })
            .find(|candidate| !taken.contains(candidate))
            .expect("some number is free")
    }

    pub fn rename(&self, device: &str, from: &str, to: &str) -> io::Result<()> {
        let _hold = self.hold();
        let to = clean_name(to).ok_or_else(|| bad_name(to))?;
        let mut file = self.load_for_change(device)?;
        if from != to && file.profiles.iter().any(|p| p.name == to) {
            return Err(invalid("Another profile already has that name."));
        }
        let profile = file
            .profiles
            .iter_mut()
            .find(|p| p.name == from)
            .ok_or_else(|| invalid("That profile doesn't exist."))?;
        profile.name = to.clone();
        for linked in file.apps.values_mut() {
            if linked == from {
                linked.clone_from(&to);
            }
        }
        if file.fallback.as_deref() == Some(from) {
            file.fallback = Some(to.clone());
        }
        if file.active.as_deref() == Some(from) {
            file.active = Some(to);
        }
        self.store(device, &file)
    }

    pub fn delete(&self, device: &str, name: &str) -> io::Result<()> {
        let _hold = self.hold();
        let mut file = self.load_for_change(device)?;
        let before = file.profiles.len();
        file.profiles.retain(|p| p.name != name);
        if file.profiles.len() == before {
            return Err(invalid("That profile doesn't exist."));
        }
        if file.active.as_deref() == Some(name) {
            file.active = None;
        }
        // An app linked to a deleted profile no longer switches anything.
        file.apps.retain(|_, linked| linked != name);
        if file.fallback.as_deref() == Some(name) {
            file.fallback = None;
        }
        self.store(device, &file)
    }

    /// Marks `name` as the profile the device now matches.
    pub fn set_active(&self, device: &str, name: &str) -> io::Result<()> {
        let _hold = self.hold();
        let mut file = self.load_for_change(device)?;
        file.active = Some(name.to_string());
        file.changed = false;
        self.store(device, &file)
    }

    /// Notes that the device was changed after its active profile was saved or applied.
    pub fn mark_changed(&self, device: &str) -> io::Result<()> {
        let _hold = self.hold();
        let mut file = self.load_for_change(device)?;
        if file.active.is_none() || file.changed {
            return Ok(());
        }
        file.changed = true;
        self.store(device, &file)
    }
}

/// Settings an Original may lack, and may be given before AnyGear first changes them.
fn added_later(v: &CapabilityValue) -> bool {
    matches!(
        v,
        CapabilityValue::WheelTuning { .. }
            | CapabilityValue::FfbCurve(_)
            | CapabilityValue::PedalRange(_)
            | CapabilityValue::RimLights(_)
    )
}

/// Whether an Original is missing this setting only because AnyGear couldn't change it then.
pub fn lacks(original: &Profile, v: &CapabilityValue) -> bool {
    added_later(v) && !original.values.iter().any(|k| same_setting(k, v))
}

fn same_setting(a: &CapabilityValue, b: &CapabilityValue) -> bool {
    match (a, b) {
        (
            CapabilityValue::WheelTuning { id: x, .. },
            CapabilityValue::WheelTuning { id: y, .. },
        ) => x == y,
        (CapabilityValue::PedalRange(x), CapabilityValue::PedalRange(y)) => x.pedal == y.pedal,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// What a key did on a layer in the original snapshot.
pub fn original_code(original: &Profile, layer: u8, key: KeyPos) -> Option<u16> {
    original.values.iter().find_map(|v| match v {
        CapabilityValue::KeyMap { layer: l, keys } if *l == layer => keys
            .iter()
            .find(|k| k.row == key.row && k.col == key.col)
            .map(|k| k.code),
        _ => None,
    })
}

/// Mod-tap, toggle and DKS keycodes: set through their own settings, never in a keymap.
fn advanced(code: u16) -> bool {
    use crate::atk::{DKS_BASE, DKS_SLOTS, TAP_HOLD_SLOTS, TD_BASE};
    (TD_BASE..TD_BASE + u16::from(TAP_HOLD_SLOTS) * 2).contains(&code)
        || (DKS_BASE..DKS_BASE + u16::from(DKS_SLOTS)).contains(&code)
}

/// The changes that would set a device to its current state.
pub fn snapshot(caps: &[CapabilityState]) -> Vec<CapabilityValue> {
    let mut out = Vec::new();
    for cap in caps {
        match cap {
            CapabilityState::Dpi {
                value,
                changeable: true,
                ..
            } => out.push(CapabilityValue::Dpi(*value)),
            // What a device can't report and AnyGear never set is left out.
            CapabilityState::PollingRate {
                hz: Some(hz),
                changeable: true,
                ..
            } => out.push(CapabilityValue::PollingRate(*hz)),
            CapabilityState::OnboardMemory { enabled } => {
                out.push(CapabilityValue::OnboardMemory(*enabled))
            }
            CapabilityState::WheelRange {
                degrees: Some(d), ..
            } => out.push(CapabilityValue::WheelRange(*d)),
            CapabilityState::WheelCentering { percent: Some(p) } => {
                out.push(CapabilityValue::WheelCentering(*p))
            }
            CapabilityState::Actuation { keys, .. } => {
                let mut by_depth: BTreeMap<u16, Vec<KeyPos>> = BTreeMap::new();
                for k in keys {
                    by_depth.entry(k.depth).or_default().push(KeyPos {
                        row: k.row,
                        col: k.col,
                    });
                }
                out.extend(
                    by_depth
                        .into_iter()
                        .map(|(depth, keys)| CapabilityValue::Actuation { keys, depth }),
                );
            }
            CapabilityState::RapidTrigger { keys, .. } => {
                let mut groups: BTreeMap<(bool, u16, u16), Vec<KeyPos>> = BTreeMap::new();
                for k in keys {
                    groups
                        .entry((k.enabled, k.press, k.release))
                        .or_default()
                        .push(KeyPos {
                            row: k.row,
                            col: k.col,
                        });
                }
                out.extend(groups.into_iter().map(|((enabled, press, release), keys)| {
                    CapabilityValue::RapidTrigger {
                        keys,
                        enabled,
                        press,
                        release,
                    }
                }));
            }
            CapabilityState::DeadZone { top, bottom, .. } => out.push(CapabilityValue::DeadZone {
                top: *top,
                bottom: *bottom,
            }),
            CapabilityState::KeyPairs { pairs, slots } => {
                for slot in 0..*slots {
                    match pairs.iter().find(|p| p.slot == slot) {
                        // A mode AnyGear can't write is left as it is.
                        Some(p) if p.mode == PairMode::Other => {}
                        Some(p) => out.push(CapabilityValue::KeyPair(*p)),
                        None => out.push(CapabilityValue::ClearKeyPair(slot)),
                    }
                }
            }
            CapabilityState::TapHold { keys, .. } => {
                out.extend(keys.iter().map(|k| CapabilityValue::TapHold {
                    key: KeyPos {
                        row: k.row,
                        col: k.col,
                    },
                    kind: k.kind,
                    tap: k.tap,
                    hold: k.hold,
                    term: k.term,
                }))
            }
            CapabilityState::Dks { keys, .. } => {
                out.extend(keys.iter().map(|k| CapabilityValue::Dks {
                    key: KeyPos {
                        row: k.row,
                        col: k.col,
                    },
                    actions: k.actions.clone(),
                }))
            }
            CapabilityState::Lighting { zones } => {
                out.extend(zones.iter().map(|z| CapabilityValue::Lighting {
                    zone: z.id.clone(),
                    effect: z.effect,
                    brightness: z.brightness,
                    speed: z.speed,
                    color: z.color,
                    colorful: z.colorful,
                }))
            }
            CapabilityState::KeyColors { keys } => {
                out.push(CapabilityValue::KeyColors(keys.clone()))
            }
            CapabilityState::KeyboardOptions(o) => out.push(CapabilityValue::KeyboardOptions(*o)),
            CapabilityState::Debounce { enabled } => out.push(CapabilityValue::Debounce(*enabled)),
            CapabilityState::Sidetone {
                percent: Some(percent),
                ..
            } => out.push(CapabilityValue::Sidetone(*percent)),
            CapabilityState::Equalizer { bands, .. } => {
                if let Some(gains) = bands.iter().map(|b| b.db).collect() {
                    out.push(CapabilityValue::Equalizer(gains));
                }
            }
            CapabilityState::AutoOff {
                minutes: Some(minutes),
                ..
            } => out.push(CapabilityValue::AutoOff(*minutes)),
            CapabilityState::FfbStrength { percent } => {
                out.push(CapabilityValue::FfbStrength(*percent))
            }
            CapabilityState::WheelTuning { settings } => {
                out.extend(settings.iter().map(|s| CapabilityValue::WheelTuning {
                    id: s.id.clone(),
                    value: s.value,
                }))
            }
            CapabilityState::FfbCurve { points } => {
                out.push(CapabilityValue::FfbCurve(points.clone()))
            }
            // A pedal whose range is empty is left as it is.
            CapabilityState::PedalRanges { pedals } => out.extend(
                pedals
                    .iter()
                    .filter(|p| p.start < p.end)
                    .cloned()
                    .map(CapabilityValue::PedalRange),
            ),
            CapabilityState::RimLights { lights, .. } => {
                out.push(CapabilityValue::RimLights(lights.clone()))
            }
            CapabilityState::DpiStages {
                stages,
                default,
                shift,
                ..
            } if !stages.is_empty() => out.push(CapabilityValue::DpiStages {
                stages: stages.clone(),
                default: *default,
                shift: *shift,
            }),
            CapabilityState::ClickFeel { buttons, .. } => out.extend(
                buttons
                    .iter()
                    .enumerate()
                    .map(|(i, b)| CapabilityValue::ClickFeel {
                        button: i as u8,
                        actuation: b.actuation,
                        rapid_trigger: b.rapid_trigger,
                        haptics: b.haptics,
                    }),
            ),
            // A button doing something AnyGear doesn't change (a macro, say) is left out.
            CapabilityState::MouseButtons { buttons } => out.extend(
                buttons
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.action != ButtonAction::Other)
                    .map(|(i, b)| CapabilityValue::MouseButton {
                        button: i as u8,
                        action: b.action,
                    }),
            ),
            CapabilityState::KeyMap { layers, .. } => {
                for (i, layer) in layers.iter().enumerate() {
                    let keys: Vec<KeyCode> = layer
                        .keys
                        .iter()
                        .filter(|k| !advanced(k.code))
                        .copied()
                        .collect();
                    if !keys.is_empty() {
                        out.push(CapabilityValue::KeyMap {
                            layer: i as u8,
                            keys,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out.sort_by_key(rank);
    out
}

/// The order changes are applied in: what keys do before how they behave, lighting after, and
/// a polling rate (which restarts a keyboard) last.
fn rank(v: &CapabilityValue) -> u8 {
    match v {
        CapabilityValue::OnboardMemory(_) | CapabilityValue::LayoutOptions(_) => 0,
        CapabilityValue::KeyMap { .. } => 1,
        CapabilityValue::TapHold { .. }
        | CapabilityValue::Dks { .. }
        | CapabilityValue::PlainKey { .. }
        | CapabilityValue::MouseButton { .. } => 2,
        CapabilityValue::KeyPair(_) | CapabilityValue::ClearKeyPair(_) => 3,
        CapabilityValue::Actuation { .. }
        | CapabilityValue::ClickFeel { .. }
        | CapabilityValue::RapidTrigger { .. }
        | CapabilityValue::DeadZone { .. } => 4,
        CapabilityValue::Lighting { .. } => 5,
        CapabilityValue::KeyColors(_) => 6,
        CapabilityValue::KeyboardOptions(_)
        | CapabilityValue::Debounce(_)
        | CapabilityValue::Sidetone(_)
        | CapabilityValue::Equalizer(_)
        | CapabilityValue::AutoOff(_) => 7,
        CapabilityValue::Dpi(_)
        | CapabilityValue::DpiStages { .. }
        | CapabilityValue::WheelRange(_)
        | CapabilityValue::WheelCentering(_)
        | CapabilityValue::FfbStrength(_)
        | CapabilityValue::WheelTuning { .. }
        | CapabilityValue::FfbCurve(_) => 8,
        // Last: the pedals or the steering wheel may be unplugged.
        CapabilityValue::PedalRange(_) | CapabilityValue::RimLights(_) => 9,
        CapabilityValue::PollingRate(_) => 9,
    }
}

fn find<'a, T>(
    caps: &'a [CapabilityState],
    pick: impl Fn(&'a CapabilityState) -> Option<T>,
) -> Option<T> {
    caps.iter().find_map(pick)
}

/// The changes needed to bring a device from `caps` to the profile's `values`, in the order
/// they should be applied. Anything already as the profile wants it is left out.
pub fn diff(caps: &[CapabilityState], values: &[CapabilityValue]) -> Vec<CapabilityValue> {
    let same_pos = |row: u8, col: u8, k: &KeyPos| k.row == row && k.col == col;
    let now = snapshot(caps);
    // A key in a snap tap pair reads its pair's actuation point and rapid trigger switch, so its
    // own settings can't be compared while a pair around it changes: set those keys regardless.
    let pairs_now: Vec<KeyPair> = find(caps, |c| match c {
        CapabilityState::KeyPairs { pairs, .. } => Some(pairs.clone()),
        _ => None,
    })
    .unwrap_or_default();
    let in_slot = |slot: u8| pairs_now.iter().find(|q| q.slot == slot);
    let mut repaired: Vec<KeyPos> = Vec::new();
    for v in values {
        let (slot, new) = match v {
            CapabilityValue::KeyPair(p) => (p.slot, Some(p)),
            CapabilityValue::ClearKeyPair(slot) => (*slot, None),
            _ => continue,
        };
        let old = in_slot(slot);
        if old != new {
            for p in old.into_iter().chain(new) {
                repaired.extend([p.first, p.second]);
            }
        }
    }
    let mut out = Vec::new();
    for v in values {
        match v {
            CapabilityValue::KeyMap { layer, keys } => {
                let current = find(caps, |c| match c {
                    CapabilityState::KeyMap { layers, .. } => layers.get(usize::from(*layer)),
                    _ => None,
                });
                let keys: Vec<KeyCode> = keys
                    .iter()
                    .filter(|k| {
                        current
                            .and_then(|l| l.keys.iter().find(|c| c.row == k.row && c.col == k.col))
                            .is_none_or(|c| c.code != k.code)
                    })
                    .copied()
                    .collect();
                if !keys.is_empty() {
                    out.push(CapabilityValue::KeyMap {
                        layer: *layer,
                        keys,
                    });
                }
            }
            CapabilityValue::Actuation { keys, depth } => {
                let current = find(caps, |c| match c {
                    CapabilityState::Actuation { keys, .. } => Some(keys),
                    _ => None,
                });
                let keys: Vec<KeyPos> = keys
                    .iter()
                    .filter(|k| {
                        repaired.contains(*k)
                            || current
                                .and_then(|all| all.iter().find(|c| same_pos(c.row, c.col, k)))
                                .is_none_or(|c| c.depth != *depth)
                    })
                    .copied()
                    .collect();
                if !keys.is_empty() {
                    out.push(CapabilityValue::Actuation {
                        keys,
                        depth: *depth,
                    });
                }
            }
            CapabilityValue::RapidTrigger {
                keys,
                enabled,
                press,
                release,
            } => {
                let current = find(caps, |c| match c {
                    CapabilityState::RapidTrigger { keys, .. } => Some(keys),
                    _ => None,
                });
                let keys: Vec<KeyPos> = keys
                    .iter()
                    .filter(|k| {
                        repaired.contains(*k)
                            || current
                                .and_then(|all| all.iter().find(|c| same_pos(c.row, c.col, k)))
                                .is_none_or(|c| {
                                    (c.enabled, c.press, c.release) != (*enabled, *press, *release)
                                })
                    })
                    .copied()
                    .collect();
                if !keys.is_empty() {
                    out.push(CapabilityValue::RapidTrigger {
                        keys,
                        enabled: *enabled,
                        press: *press,
                        release: *release,
                    });
                }
            }
            CapabilityValue::KeyColors(keys) => {
                let current = find(caps, |c| match c {
                    CapabilityState::KeyColors { keys } => Some(keys),
                    _ => None,
                });
                let keys: Vec<KeyColor> = keys
                    .iter()
                    .filter(|k| {
                        current
                            .and_then(|all| all.iter().find(|c| c.row == k.row && c.col == k.col))
                            .is_none_or(|c| c.color != k.color)
                    })
                    .copied()
                    .collect();
                if !keys.is_empty() {
                    out.push(CapabilityValue::KeyColors(keys));
                }
            }
            CapabilityValue::KeyPair(p) => {
                let current: Option<&KeyPair> = find(caps, |c| match c {
                    CapabilityState::KeyPairs { pairs, .. } => {
                        pairs.iter().find(|q| q.slot == p.slot)
                    }
                    _ => None,
                });
                if current != Some(p) {
                    out.push(v.clone());
                }
            }
            CapabilityValue::ClearKeyPair(slot) => {
                let used = find(caps, |c| match c {
                    CapabilityState::KeyPairs { pairs, .. } => {
                        pairs.iter().find(|q| q.slot == *slot)
                    }
                    _ => None,
                })
                .is_some();
                if used {
                    out.push(v.clone());
                }
            }
            other => {
                if !now.contains(other) {
                    out.push(other.clone());
                }
            }
        }
    }
    out.sort_by_key(rank);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{KeyDepth, KeyLayer, KeyRapid, MouseButton, TapHoldKey, TapHoldKind};

    fn keyboard(depth_esc: u16, esc: u16, f1_fn: u16) -> Vec<CapabilityState> {
        vec![
            CapabilityState::PollingRate {
                hz: Some(8000),
                choices: vec![1000, 8000],
                changeable: true,
            },
            CapabilityState::Actuation {
                keys: vec![
                    KeyDepth {
                        row: 0,
                        col: 0,
                        code: esc,
                        depth: depth_esc,
                    },
                    KeyDepth {
                        row: 0,
                        col: 1,
                        code: 0x3a,
                        depth: 1200,
                    },
                ],
                min: 100,
                max: 3300,
            },
            CapabilityState::RapidTrigger {
                keys: vec![KeyRapid {
                    row: 0,
                    col: 0,
                    enabled: false,
                    press: 300,
                    release: 300,
                }],
                min: 1,
                max: 3300,
            },
            CapabilityState::TapHold {
                keys: vec![TapHoldKey {
                    row: 0,
                    col: 1,
                    kind: TapHoldKind::ModTap,
                    tap: 0x3a,
                    hold: 0xe0,
                    term: 200,
                }],
                slots: 20,
            },
            CapabilityState::KeyMap {
                layout: vec![],
                layout_options: None,
                layers: vec![
                    KeyLayer {
                        name: "Windows".into(),
                        keys: vec![
                            KeyCode {
                                row: 0,
                                col: 0,
                                code: esc,
                            },
                            KeyCode {
                                row: 0,
                                col: 1,
                                code: 0x5700,
                            },
                        ],
                    },
                    KeyLayer {
                        name: "Windows Fn".into(),
                        keys: vec![
                            KeyCode {
                                row: 0,
                                col: 0,
                                code: 0x7e40,
                            },
                            KeyCode {
                                row: 0,
                                col: 1,
                                code: f1_fn,
                            },
                        ],
                    },
                ],
            },
        ]
    }

    #[test]
    fn a_snapshot_groups_keys_and_leaves_out_advanced_codes() {
        let values = snapshot(&keyboard(1200, 0x29, 0xb3));
        assert!(values.contains(&CapabilityValue::Actuation {
            keys: vec![KeyPos { row: 0, col: 0 }, KeyPos { row: 0, col: 1 }],
            depth: 1200,
        }));
        // The TD(0) key is restored through its mod-tap, not its keymap code.
        assert!(values.contains(&CapabilityValue::KeyMap {
            layer: 0,
            keys: vec![KeyCode {
                row: 0,
                col: 0,
                code: 0x29
            }],
        }));
        assert!(matches!(
            values.first(),
            Some(CapabilityValue::KeyMap { .. })
        ));
        assert_eq!(values.last(), Some(&CapabilityValue::PollingRate(8000)));
    }

    #[test]
    fn a_mouse_snapshot_leaves_out_buttons_anygear_does_not_change() {
        let caps = vec![
            CapabilityState::PollingRate {
                hz: Some(1000),
                choices: vec![500, 1000],
                changeable: true,
            },
            CapabilityState::OnboardMemory { enabled: true },
            CapabilityState::DpiStages {
                stages: vec![400, 800],
                default: 1,
                shift: 0,
                min: 100,
                max: 25600,
                step: 50,
                choices: Vec::new(),
                fixed: false,
            },
            CapabilityState::MouseButtons {
                buttons: vec![
                    MouseButton {
                        name: "Left".into(),
                        action: ButtonAction::Mouse { button: 1 },
                    },
                    MouseButton {
                        name: "Back".into(),
                        action: ButtonAction::Other,
                    },
                ],
            },
        ];
        let values = snapshot(&caps);
        assert_eq!(
            values,
            vec![
                CapabilityValue::OnboardMemory(true),
                CapabilityValue::MouseButton {
                    button: 0,
                    action: ButtonAction::Mouse { button: 1 }
                },
                CapabilityValue::DpiStages {
                    stages: vec![400, 800],
                    default: 1,
                    shift: 0
                },
                CapabilityValue::PollingRate(1000),
            ]
        );
        let back = CapabilityValue::MouseButton {
            button: 1,
            action: ButtonAction::Mouse { button: 4 },
        };
        let mut wanted = values.clone();
        wanted.push(back.clone());
        assert_eq!(diff(&caps, &wanted), vec![back]);
    }

    #[test]
    fn a_diff_keeps_only_what_differs_in_order() {
        let saved = snapshot(&keyboard(1200, 0x29, 0xb3));
        assert!(diff(&keyboard(1200, 0x29, 0xb3), &saved).is_empty());
        let changes = diff(&keyboard(800, 0x04, 0xb3), &saved);
        assert_eq!(
            changes,
            vec![
                CapabilityValue::KeyMap {
                    layer: 0,
                    keys: vec![KeyCode {
                        row: 0,
                        col: 0,
                        code: 0x29
                    }],
                },
                CapabilityValue::Actuation {
                    keys: vec![KeyPos { row: 0, col: 0 }],
                    depth: 1200,
                },
            ]
        );
    }

    #[test]
    fn the_original_gives_back_keyboard_functions() {
        let p = Profile {
            format: FORMAT,
            name: ORIGINAL.into(),
            device: "373b:1220".into(),
            saved_at: 0,
            values: snapshot(&keyboard(1200, 0x29, 0xb3)),
        };
        assert_eq!(
            original_code(&p, 1, KeyPos { row: 0, col: 0 }),
            Some(0x7e40)
        );
        assert_eq!(original_code(&p, 2, KeyPos { row: 0, col: 0 }), None);
    }

    fn temp(name: &str) -> Profiles {
        let dir =
            std::env::temp_dir().join(format!("anygear-profiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Profiles::new(dir)
    }

    fn profile(name: &str) -> Profile {
        Profile {
            format: FORMAT,
            name: name.into(),
            device: "373b:1220".into(),
            saved_at: 1,
            values: vec![CapabilityValue::PollingRate(1000)],
        }
    }

    #[test]
    fn saves_renames_and_deletes_profiles() {
        let p = temp("crud");
        let d = "373b:1220";
        assert!(p.list(d).profiles.is_empty());
        p.save(profile("  Gaming "), true).unwrap();
        p.save(profile("Typing"), true).unwrap();
        p.save(profile("Imported"), false).unwrap();
        let list = p.list(d);
        assert_eq!(
            list.profiles
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>(),
            ["Gaming", "Imported", "Typing"]
        );
        assert_eq!(list.active.as_deref(), Some("Typing"));
        p.mark_changed(d).unwrap();
        assert!(p.list(d).changed);
        p.rename(d, "Typing", "Work").unwrap();
        assert_eq!(p.list(d).active.as_deref(), Some("Work"));
        assert!(p.rename(d, "Work", "Gaming").is_err());
        p.delete(d, "Work").unwrap();
        assert_eq!(p.list(d).active, None);
        assert_eq!(p.free_name(d, "Gaming"), "Gaming (2)");
        let refused = p.save(profile("original"), true).unwrap_err().to_string();
        assert!(refused.starts_with("Original is kept"), "{refused}");
        assert!(p.save(profile("   "), true).is_err());
    }

    #[test]
    fn apps_switch_to_their_profile_and_follow_renames_and_deletes() {
        let p = temp("apps");
        let d = "373b:1220";
        p.save(profile("Gaming"), true).unwrap();
        p.save(profile("Typing"), true).unwrap();
        assert!(p.link_app(d, "game.exe", "Nope").is_err());
        p.link_app(d, r"C:\Games\Game.EXE", "Gaming").unwrap();
        p.set_fallback(d, Some("Typing")).unwrap();
        let list = p.list(d);
        assert_eq!(
            list.apps,
            [AppLink {
                app: "game.exe".into(),
                profile: "Gaming".into()
            }]
        );
        assert_eq!(
            pick(&list.apps, list.fallback.as_deref(), "/x/GAME.exe"),
            Some("Gaming")
        );
        assert_eq!(
            pick(&list.apps, list.fallback.as_deref(), "notepad.exe"),
            Some("Typing")
        );
        assert_eq!(pick(&list.apps, None, "notepad.exe"), None);
        assert_eq!(p.switching_devices(), [d]);

        p.rename(d, "Gaming", "Racing").unwrap();
        let list = p.list(d);
        assert_eq!(list.apps[0].profile, "Racing");
        p.delete(d, "Typing").unwrap();
        assert_eq!(p.list(d).fallback, None);
        p.delete(d, "Racing").unwrap();
        assert!(p.list(d).apps.is_empty());
        assert!(p.switching_devices().is_empty());
        assert!(p.unlink_app(d, "game.exe").is_err());
    }

    #[test]
    fn app_names_keep_only_the_program_name() {
        assert_eq!(clean_app("  /usr/bin/Firefox ").as_deref(), Some("firefox"));
        assert_eq!(clean_app(r"C:\x\Game.exe").as_deref(), Some("game.exe"));
        assert_eq!(clean_app("   "), None);
        assert_eq!(clean_app("a\u{7}b"), None);
    }

    #[test]
    fn the_original_is_kept_once() {
        let p = temp("original");
        assert!(p.keep_original(&profile("x")).unwrap());
        let mut later = profile("y");
        later.values.clear();
        assert!(!p.keep_original(&later).unwrap());
        let list = p.list("373b:1220");
        assert_eq!(list.profiles[0].name, ORIGINAL);
        assert!(list.profiles[0].original);
        assert_eq!(p.get("373b:1220", ORIGINAL).unwrap().values.len(), 1);
    }

    #[test]
    fn an_original_gains_settings_it_could_not_have_had() {
        let p = temp("original-gains");
        p.keep_original(&profile("x")).unwrap();
        let tuning = |id: &str, value| CapabilityValue::WheelTuning {
            id: id.into(),
            value,
        };
        let mut now = profile("x");
        let first = now.values.len();
        now.values.push(tuning("damping", 20));
        assert!(lacks(&profile("x"), &tuning("damping", 5)));
        assert!(p.keep_original(&now).unwrap());
        // Kept once: a later value isn't the original.
        now.values = vec![tuning("damping", 90), tuning("friction", 30)];
        assert!(p.keep_original(&now).unwrap());
        let kept = p.original(&now.device).unwrap();
        assert_eq!(kept.values.len(), first + 2);
        assert_eq!(
            kept.values[first..],
            [tuning("damping", 20), tuning("friction", 30)]
        );
    }

    #[test]
    fn a_damaged_file_is_kept_aside_instead_of_overwritten() {
        let p = temp("damaged");
        let d = "373b:1220";
        std::fs::create_dir_all(&p.dir).unwrap();
        let path = p.path(d, false);
        std::fs::write(&path, "{ not json").unwrap();
        assert!(p.list(d).profiles.is_empty(), "listing never fails");
        p.save(profile("Gaming"), true).unwrap();
        assert_eq!(
            std::fs::read_to_string(path.with_extension("damaged.json")).unwrap(),
            "{ not json"
        );
        assert_eq!(p.list(d).profiles.len(), 1);
    }

    #[test]
    fn keys_around_a_changed_pair_are_set_even_if_they_read_the_same() {
        // Esc and F1 read 1200 because they are a pair now; the profile has no pair, so their
        // own settings show only once the pair is gone, and must be set regardless.
        let mut caps = keyboard(1200, 0x29, 0xb3);
        let (esc, f1) = (KeyPos { row: 0, col: 0 }, KeyPos { row: 0, col: 1 });
        caps.push(CapabilityState::KeyPairs {
            pairs: vec![KeyPair {
                slot: 0,
                first: esc,
                second: f1,
                mode: PairMode::LastPressed,
            }],
            slots: 1,
        });
        let wanted = [
            CapabilityValue::ClearKeyPair(0),
            CapabilityValue::Actuation {
                keys: vec![esc, f1],
                depth: 1200,
            },
            CapabilityValue::RapidTrigger {
                keys: vec![esc],
                enabled: false,
                press: 300,
                release: 300,
            },
        ];
        assert_eq!(diff(&caps, &wanted), wanted.to_vec());
        // With the pair staying as it is, nothing needs doing.
        let same = [
            CapabilityValue::KeyPair(KeyPair {
                slot: 0,
                first: esc,
                second: f1,
                mode: PairMode::LastPressed,
            }),
            wanted[1].clone(),
            wanted[2].clone(),
        ];
        assert!(diff(&caps, &same).is_empty());
    }
}
