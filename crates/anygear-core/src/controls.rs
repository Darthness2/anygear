//! Turning a connected device into the controls the app shows, and applying changes.
//!
//! The service writes only to devices that match a bundled definition, and only changes that
//! definition allows.

use crate::capability::{
    CapabilityState, CapabilityValue, ControlsState, DeviceControls, LiveInputs, MouseButton,
};
use crate::definitions::{self, Definition, Status};
use crate::device::PhysicalDevice;
use crate::hidpp::{self, Hidpp, HidppError};
use crate::profiles::{self, Profile, Profiles};
use crate::store::{self, Store};
use crate::transport::HidTransport;
use crate::{atk, logitech, logitech_wheel};

pub trait Controls: Send + Sync {
    /// The device's controls, or `None` when AnyGear has no definition for it.
    fn controls(&self, device: &PhysicalDevice) -> Result<Option<DeviceControls>, String>;
    /// Applies a change and returns the controls as they are afterwards.
    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String>;
    /// The device's live state (a wheel's steering and pedals), when its definition allows it.
    fn inputs(&self, _device: &PhysicalDevice) -> Result<Option<LiveInputs>, String> {
        Ok(None)
    }
    /// Applies several changes in order and returns the controls once, afterwards. Used to
    /// apply a profile.
    fn set_many(
        &self,
        device: &PhysicalDevice,
        values: Vec<CapabilityValue>,
    ) -> Result<DeviceControls, String> {
        let mut last = None;
        for value in values {
            last = Some(self.set(device, value)?);
        }
        match last {
            Some(controls) => Ok(controls),
            None => self
                .controls(device)?
                .ok_or_else(|| "AnyGear can't change settings on this device yet.".to_string()),
        }
    }
    /// Whether every change would be allowed on this device, without making any.
    fn check(&self, _device: &PhysicalDevice, _values: &[CapabilityValue]) -> Result<(), String> {
        Ok(())
    }
    /// Lights a wheel's first `count` rev lights, to test them. Not a setting: the wheel forgets
    /// it and games take the lights over, so it never touches profiles.
    fn lights(&self, _device: &PhysicalDevice, _count: u8) -> Result<(), String> {
        Err("This device has no lights AnyGear can test.".into())
    }
}

const LOGITECH: u16 = 0x046d;

/// The real implementation, talking to hardware.
pub struct HidControls {
    store: Store,
    profiles: Option<Profiles>,
}

impl HidControls {
    /// `store` remembers settings devices can't report themselves.
    pub fn new(store: Store) -> Self {
        Self {
            store,
            profiles: None,
        }
    }

    /// Keeps each device's original settings here before AnyGear first changes it.
    pub fn with_profiles(mut self, profiles: Profiles) -> Self {
        self.profiles = Some(profiles);
        self
    }
}

const NOT_ALLOWED: &str = "That setting or value isn't allowed for this device.";

/// Where a device's definition was found.
enum Resolved {
    /// A device plugged in directly.
    Wired(Definition),
    /// A HID++ device behind a receiver, at this slot.
    Paired(Definition, u8),
}

fn has_hidpp(device: &PhysicalDevice) -> bool {
    device
        .interfaces
        .iter()
        .any(|i| i.usage_page == 0xff00 && (i.usage == 1 || i.usage == 2))
}

fn resolve(device: &PhysicalDevice) -> Result<Option<Resolved>, String> {
    if let Some(def) = definitions::for_wired(device.vendor_id, device.product_id) {
        return Ok(Some(Resolved::Wired(def)));
    }
    if device.vendor_id != LOGITECH || !has_hidpp(device) {
        return Ok(None);
    }
    // Perhaps a receiver: look at what is paired to it (register reads only).
    let transport = HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
    let paired = hidpp::receiver_paired_wpids(&transport).map_err(|e| e.to_string())?;
    for (slot, wpid) in paired {
        if let Some(def) = definitions::for_wireless(device.vendor_id, wpid) {
            return Ok(Some(Resolved::Paired(def, slot)));
        }
    }
    Ok(None)
}

fn wrap(def: &Definition, through_receiver: bool, state: ControlsState) -> DeviceControls {
    DeviceControls {
        name: def.name.clone(),
        definition: def.id.clone(),
        kind: def.kind.clone(),
        experimental: def.status != Status::Confirmed,
        untested: def.status == Status::Untested,
        through_receiver,
        asleep: false,
        pending: Vec::new(),
        state,
    }
}

fn hidpp_state(def: &Definition, dev: &mut Hidpp<HidTransport>) -> Result<ControlsState, String> {
    match logitech::read_all(dev) {
        Ok(caps) => Ok(ControlsState::Ready {
            capabilities: caps
                .into_iter()
                .filter(|c| def.allows_state(c))
                .map(|c| narrow(def, c))
                .collect(),
        }),
        Err(HidppError::NotResponding) => Ok(ControlsState::NotResponding),
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

/// Lets the definition narrow what the keyboard says it can do.
fn narrow(def: &Definition, cap: CapabilityState) -> CapabilityState {
    let clamp = |min: u16, max: u16, range: &Option<definitions::Range>| match range {
        Some(r) => (min.max(r.min), max.min(r.max)),
        None => (min, max),
    };
    match cap {
        CapabilityState::Actuation { keys, min, max } => {
            let (min, max) = clamp(min, max, &def.actuation);
            CapabilityState::Actuation { keys, min, max }
        }
        CapabilityState::RapidTrigger { keys, min, max } => {
            let (min, max) = clamp(min, max, &def.rapid_trigger);
            CapabilityState::RapidTrigger { keys, min, max }
        }
        CapabilityState::DeadZone { top, bottom, .. } => CapabilityState::DeadZone {
            top,
            bottom,
            max: def.dead_zone.as_ref().map_or(0, |r| r.max),
        },
        CapabilityState::DpiStages {
            stages,
            default,
            shift,
            min,
            max,
            step,
        } => {
            let (min, max) = clamp(min, max, &def.dpi);
            CapabilityState::DpiStages {
                stages,
                default,
                shift,
                min,
                max,
                step,
            }
        }
        // Only the buttons the definition names, by those names.
        CapabilityState::MouseButtons { buttons } => CapabilityState::MouseButtons {
            buttons: buttons
                .into_iter()
                .zip(def.buttons.iter().flatten())
                .map(|(b, name)| MouseButton {
                    name: name.clone(),
                    ..b
                })
                .collect(),
        },
        other => other,
    }
}

fn open_atk(device: &PhysicalDevice) -> Result<atk::Atk<HidTransport>, String> {
    HidTransport::open(device, &atk::COLLECTION)
        .map(atk::Atk::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

/// What the definition lets AnyGear read and show for an ATK keyboard.
fn atk_features(def: &Definition) -> atk::Features {
    let allows = |name: &str| def.capabilities.iter().any(|c| c == name);
    atk::Features {
        layers: if allows("key_map") {
            def.layers.clone().unwrap_or_default()
        } else {
            Vec::new()
        },
        layout: def
            .matrix
            .as_ref()
            .map(|m| m.layout_codes())
            .unwrap_or_default(),
        pair_slots: if allows("key_pairs") {
            def.key_pair_slots.unwrap_or(0)
        } else {
            0
        },
        zones: if allows("lighting") {
            def.light_zones
                .iter()
                .flatten()
                .filter_map(|z| atk::Zone::from_id(z))
                .collect()
        } else {
            Vec::new()
        },
        key_colors: allows("key_colors"),
        options: allows("keyboard_options"),
        polling: allows("polling_rate"),
    }
}

fn atk_matrix(def: &Definition) -> Result<atk::Matrix, String> {
    let m = def
        .matrix
        .as_ref()
        .ok_or("This keyboard's definition has no key matrix.")?;
    Ok(atk::Matrix {
        rows: m.rows,
        cols: m.cols,
    })
}

/// Whether the definition allows a change. A key may also go back to what it did when AnyGear
/// first saw the keyboard, even to one of the keyboard's own functions.
fn allowed(def: &Definition, original: Option<&Profile>, value: &CapabilityValue) -> bool {
    match value {
        CapabilityValue::KeyMap { layer, keys } => def.keymap_ok(*layer, keys, |k| {
            original.and_then(|p| profiles::original_code(p, *layer, k))
        }),
        other => def.allows_value(other),
    }
}

fn atk_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let matrix = atk_matrix(def)?;
    let caps = atk::read_all(&open_atk(device)?, matrix, &atk_features(def))
        .map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps
            .into_iter()
            .filter(|c| def.allows_state(c))
            .map(|c| narrow(def, c))
            .collect(),
    })
}

impl HidControls {
    fn wheel_state(&self, def: &Definition, device: &PhysicalDevice) -> ControlsState {
        let remembered = self
            .store
            .get(&store::device_key(device.vendor_id, device.product_id));
        let mut capabilities = Vec::new();
        if let Some(range) = &def.wheel_range {
            capabilities.push(CapabilityState::WheelRange {
                degrees: remembered.get("wheel_range").copied(),
                min: range.min,
                max: range.max,
            });
        }
        capabilities.push(CapabilityState::WheelCentering {
            percent: remembered
                .get("wheel_centering")
                .map(|v| (*v).min(100) as u8),
        });
        if let Some(live) = &def.live_input {
            capabilities.push(CapabilityState::LiveInput {
                pedals: live.pedals.iter().map(|p| p.name.clone()).collect(),
            });
        }
        if let Some(leds) = def.rev_lights {
            capabilities.push(CapabilityState::RevLights { leds });
        }
        ControlsState::Ready {
            capabilities: capabilities
                .into_iter()
                .filter(|c| def.allows_state(c))
                .collect(),
        }
    }

    fn state(
        &self,
        resolved: &Resolved,
        device: &PhysicalDevice,
    ) -> Result<DeviceControls, String> {
        match resolved {
            Resolved::Wired(def) if def.family == "logitech-wheel" => {
                Ok(wrap(def, false, self.wheel_state(def, device)))
            }
            Resolved::Wired(def) if def.family == "atk-he" => {
                Ok(wrap(def, false, atk_state(def, device)?))
            }
            Resolved::Wired(def) => {
                let t =
                    HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
                Ok(wrap(
                    def,
                    false,
                    hidpp_state(def, &mut Hidpp::new(t, hidpp::WIRED))?,
                ))
            }
            Resolved::Paired(def, slot) => {
                let t =
                    HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
                Ok(wrap(
                    def,
                    true,
                    hidpp_state(def, &mut Hidpp::new(t, *slot))?,
                ))
            }
        }
    }
}

impl Controls for HidControls {
    fn inputs(&self, device: &PhysicalDevice) -> Result<Option<LiveInputs>, String> {
        let Some(Resolved::Wired(def)) = resolve(device)? else {
            return Ok(None);
        };
        match (
            &def.live_input,
            def.capabilities.iter().any(|c| c == "live_input"),
        ) {
            (Some(live), true) => crate::joystick::read(device, live).map(Some),
            _ => Ok(None),
        }
    }

    fn controls(&self, device: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
        let Some(resolved) = resolve(device)? else {
            return Ok(None);
        };
        self.state(&resolved, device).map(Some)
    }

    fn lights(&self, device: &PhysicalDevice, count: u8) -> Result<(), String> {
        let Some(Resolved::Wired(def)) = resolve(device)? else {
            return Err("This device has no lights AnyGear can test.".into());
        };
        if def.family != "logitech-wheel" || !def.allows_lights(count) {
            return Err(NOT_ALLOWED.into());
        }
        let t = HidTransport::open(device, &logitech_wheel::COLLECTION)
            .map_err(|e| format!("Could not open the wheel: {e}"))?;
        logitech_wheel::set_lights(&t, count)
            .map_err(|e| format!("The wheel didn't accept the change: {e}"))
    }

    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String> {
        self.set_many(device, vec![value])
    }

    fn check(&self, device: &PhysicalDevice, values: &[CapabilityValue]) -> Result<(), String> {
        let Some(resolved) = resolve(device)? else {
            return Err("AnyGear can't change settings on this device yet.".into());
        };
        let (Resolved::Wired(def) | Resolved::Paired(def, _)) = &resolved;
        let original = self.original(device);
        if values.iter().all(|v| allowed(def, original.as_ref(), v)) {
            Ok(())
        } else {
            Err(NOT_ALLOWED.into())
        }
    }

    fn set_many(
        &self,
        device: &PhysicalDevice,
        values: Vec<CapabilityValue>,
    ) -> Result<DeviceControls, String> {
        let Some(resolved) = resolve(device)? else {
            return Err("AnyGear can't change settings on this device yet.".into());
        };
        let (Resolved::Wired(def) | Resolved::Paired(def, _)) = &resolved;
        let original = self.original(device);
        // Check everything first, so a refused value never leaves a half-applied profile.
        if !values.iter().all(|v| allowed(def, original.as_ref(), v)) {
            return Err(NOT_ALLOWED.into());
        }
        if values.is_empty() {
            return self.state(&resolved, device);
        }
        if original.is_none() {
            self.keep_original(&resolved, device);
        }
        let total = values.len();
        let mut restarted = None;
        for (i, value) in values.into_iter().enumerate() {
            let restarts =
                matches!(value, CapabilityValue::PollingRate(_)) && def.family == "atk-he";
            self.apply_one(&resolved, device, value)
                .map_err(|e| match (total, i) {
                    (1, _) => e,
                    (_, 0) => format!("{e} Nothing was changed."),
                    _ => format!("{e} The {i} changes before it were applied."),
                })?;
            if restarts {
                // The keyboard restarts to apply it; wait until it answers again.
                restarted = Some(self.wait_for_restart(&resolved, device)?);
            }
        }
        match restarted {
            Some(state) if total == 1 => Ok(state),
            _ => self.state(&resolved, device),
        }
    }
}

impl HidControls {
    fn original(&self, device: &PhysicalDevice) -> Option<Profile> {
        self.profiles
            .as_ref()?
            .original(&store::device_key(device.vendor_id, device.product_id))
    }

    /// Saves how the device is now as its "Original" profile. A failure here never stops the
    /// change itself.
    fn keep_original(&self, resolved: &Resolved, device: &PhysicalDevice) {
        let Some(profiles) = &self.profiles else {
            return;
        };
        let Ok(DeviceControls {
            state: ControlsState::Ready { capabilities },
            ..
        }) = self.state(resolved, device)
        else {
            return;
        };
        let original = Profile {
            format: profiles::FORMAT,
            name: profiles::ORIGINAL.to_string(),
            device: store::device_key(device.vendor_id, device.product_id),
            saved_at: profiles::now(),
            values: profiles::snapshot(&capabilities),
        };
        if let Err(e) = profiles.keep_original(&original) {
            eprintln!("anygear: couldn't keep the original settings: {e}");
        }
    }

    fn wait_for_restart(
        &self,
        resolved: &Resolved,
        device: &PhysicalDevice,
    ) -> Result<DeviceControls, String> {
        for _ in 0..12 {
            crate::clock::sleep(std::time::Duration::from_millis(500));
            if let Ok(state) = self.state(resolved, device) {
                return Ok(state);
            }
        }
        Err("The polling rate was sent, but the keyboard hasn't come back yet. Unplug it and plug it back in if it doesn't reappear.".into())
    }

    /// Makes one change the definition has already allowed.
    fn apply_one(
        &self,
        resolved: &Resolved,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<(), String> {
        match (resolved, value) {
            (Resolved::Wired(def), value) if def.family == "logitech-wheel" => {
                let t = HidTransport::open(device, &logitech_wheel::COLLECTION)
                    .map_err(|e| format!("Could not open the wheel: {e}"))?;
                let key = store::device_key(device.vendor_id, device.product_id);
                let (name, stored) = match value {
                    CapabilityValue::WheelRange(degrees) => {
                        logitech_wheel::set_range(&t, degrees)
                            .map_err(|e| format!("The wheel didn't accept the change: {e}"))?;
                        ("wheel_range", degrees)
                    }
                    CapabilityValue::WheelCentering(percent) => {
                        logitech_wheel::set_centering(&t, percent)
                            .map_err(|e| format!("The wheel didn't accept the change: {e}"))?;
                        ("wheel_centering", u16::from(percent))
                    }
                    _ => return Err("That setting isn't available on this wheel.".into()),
                };
                self.store
                    .set(&key, name, stored)
                    .map_err(|e| format!("Applied, but AnyGear couldn't remember it: {e}"))?;
            }
            (Resolved::Wired(def), value) if def.family == "atk-he" => {
                let pair_slots = atk_features(def).pair_slots;
                // Actuation goes key by key, so keys before a refused one have already moved.
                let partly =
                    matches!(&value, CapabilityValue::Actuation { keys, .. } if keys.len() > 1);
                atk::apply(&open_atk(device)?, atk_matrix(def)?, pair_slots, &value).map_err(
                    |e| {
                        let e = capitalise(&e.to_string());
                        if partly {
                            format!("{e} Some of the keys may already have changed; the page shows each key as it is now.")
                        } else {
                            format!("{e} Nothing else was changed.")
                        }
                    },
                )?;
            }
            (Resolved::Wired(_), value) => {
                let t =
                    HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
                logitech::apply(&mut Hidpp::new(t, hidpp::WIRED), value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Paired(_, slot), value) => {
                let t =
                    HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
                logitech::apply(&mut Hidpp::new(t, *slot), value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
        }
        Ok(())
    }
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// Fixed answers, for testing clients and the service without hardware.
pub struct MockControls {
    pub controls: Option<DeviceControls>,
    pub set_result: Result<DeviceControls, String>,
}

impl Controls for MockControls {
    fn controls(&self, _device: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
        Ok(self.controls.clone())
    }
    fn set(
        &self,
        _device: &PhysicalDevice,
        _value: CapabilityValue,
    ) -> Result<DeviceControls, String> {
        self.set_result.clone()
    }
}
