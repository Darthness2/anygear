//! Turning a connected device into the controls the app shows, and applying changes.
//!
//! The service writes only to devices that match a bundled definition, and only changes that
//! definition allows.

use crate::capability::{
    CapabilityState, CapabilityValue, ControlsState, DeviceControls, LiveInputs,
};
use crate::definitions::{self, Definition, Status};
use crate::device::PhysicalDevice;
use crate::hidpp::{self, Hidpp, HidppError};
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
}

const LOGITECH: u16 = 0x046d;

/// The real implementation, talking to hardware.
pub struct HidControls {
    store: Store,
}

impl HidControls {
    /// `store` remembers settings devices can't report themselves.
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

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
        experimental: def.status == Status::Experimental,
        through_receiver,
        asleep: false,
        pending: Vec::new(),
        state,
    }
}

fn hidpp_state(def: &Definition, dev: &mut Hidpp<HidTransport>) -> Result<ControlsState, String> {
    match logitech::read_all(dev) {
        Ok(caps) => Ok(ControlsState::Ready {
            capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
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

fn atk_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let m = def
        .matrix
        .ok_or("This keyboard's definition has no key matrix.")?;
    let matrix = atk::Matrix {
        rows: m.rows,
        cols: m.cols,
    };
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

    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String> {
        let Some(resolved) = resolve(device)? else {
            return Err("AnyGear can't change settings on this device yet.".into());
        };
        let (Resolved::Wired(def) | Resolved::Paired(def, _)) = &resolved;
        if !def.allows_value(&value) {
            return Err("That setting or value isn't allowed for this device.".into());
        }
        match (&resolved, value) {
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
                let m = def
                    .matrix
                    .ok_or("This keyboard's definition has no key matrix.")?;
                let matrix = atk::Matrix {
                    rows: m.rows,
                    cols: m.cols,
                };
                atk::apply(&open_atk(device)?, matrix, &value).map_err(|e| {
                    format!("{} Nothing else was changed.", capitalise(&e.to_string()))
                })?;
                if matches!(value, CapabilityValue::PollingRate(_)) {
                    // The keyboard restarts to apply it; wait until it answers again.
                    for _ in 0..12 {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        if let Ok(state) = self.state(&resolved, device) {
                            return Ok(state);
                        }
                    }
                    return Err("The polling rate was sent, but the keyboard hasn't come back yet. Unplug it and plug it back in if it doesn't reappear.".into());
                }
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
        self.state(&resolved, device)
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
