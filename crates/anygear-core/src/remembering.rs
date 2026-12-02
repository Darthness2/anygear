//! Keeps a device usable while it sleeps.
//!
//! Wireless mice fall asleep within a minute of not moving, for example while someone types.
//! This layer remembers each device's last known settings, keeps showing them while it sleeps,
//! and queues changes made in the meantime. Queued changes are checked against what the device
//! last reported and are applied, in order, the next time it answers.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::capability::{CapabilityState, CapabilityValue, ControlsState, DeviceControls};
use crate::controls::Controls;
use crate::device::PhysicalDevice;

pub struct Remembering<C: Controls> {
    inner: C,
    last: Mutex<HashMap<String, DeviceControls>>,
    pending: Mutex<HashMap<String, Vec<CapabilityValue>>>,
}

fn key(d: &PhysicalDevice) -> String {
    format!("{:04x}:{:04x}", d.vendor_id, d.product_id)
}

fn same_kind(a: &CapabilityValue, b: &CapabilityValue) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// Applies a change to remembered settings, refusing what the device wouldn't accept.
pub fn apply_to(caps: &mut [CapabilityState], value: CapabilityValue) -> Result<(), String> {
    let refused = || "That value isn't one this device accepts.".to_string();
    let locked = || {
        "Onboard memory is on, so the device uses the settings saved in it. Turn onboard memory off to change this."
            .to_string()
    };
    match value {
        CapabilityValue::Dpi(dpi) => {
            let Some(CapabilityState::Dpi {
                value,
                choices,
                changeable,
            }) = caps
                .iter_mut()
                .find(|c| matches!(c, CapabilityState::Dpi { .. }))
            else {
                return Err(refused());
            };
            if !*changeable {
                return Err(locked());
            }
            if !choices.contains(&dpi) {
                return Err(refused());
            }
            *value = dpi;
        }
        CapabilityValue::PollingRate(rate) => {
            let Some(CapabilityState::PollingRate {
                hz,
                choices,
                changeable,
            }) = caps
                .iter_mut()
                .find(|c| matches!(c, CapabilityState::PollingRate { .. }))
            else {
                return Err(refused());
            };
            if !*changeable {
                return Err(locked());
            }
            if !choices.contains(&rate) {
                return Err(refused());
            }
            *hz = rate;
        }
        CapabilityValue::OnboardMemory(on) => {
            let Some(CapabilityState::OnboardMemory { enabled }) = caps
                .iter_mut()
                .find(|c| matches!(c, CapabilityState::OnboardMemory { .. }))
            else {
                return Err(refused());
            };
            *enabled = on;
            for cap in caps.iter_mut() {
                match cap {
                    CapabilityState::Dpi { changeable, .. }
                    | CapabilityState::PollingRate { changeable, .. } => *changeable = !on,
                    _ => {}
                }
            }
        }
        CapabilityValue::WheelRange(_)
        | CapabilityValue::WheelCentering(_)
        | CapabilityValue::Actuation { .. }
        | CapabilityValue::RapidTrigger { .. }
        | CapabilityValue::DeadZone { .. }
        | CapabilityValue::KeyPair(_)
        | CapabilityValue::ClearKeyPair(_)
        | CapabilityValue::TapHold { .. }
        | CapabilityValue::Dks { .. }
        | CapabilityValue::PlainKey { .. }
        | CapabilityValue::Lighting { .. }
        | CapabilityValue::KeyColors(_)
        | CapabilityValue::KeyboardOptions(_)
        | CapabilityValue::KeyMap { .. } => {
            // Wired wheels and keyboards never sleep; there is nothing to remember these against.
            return Err(refused());
        }
    }
    Ok(())
}

impl<C: Controls> Remembering<C> {
    pub fn new(inner: C) -> Self {
        Self {
            inner,
            last: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
        }
    }

    /// The remembered settings marked as asleep, with any queued changes.
    fn asleep_view(&self, k: &str) -> Option<DeviceControls> {
        let mut view = self.last.lock().unwrap().get(k)?.clone();
        view.asleep = true;
        view.pending = self
            .pending
            .lock()
            .unwrap()
            .get(k)
            .cloned()
            .unwrap_or_default();
        Some(view)
    }
}

impl<C: Controls> Controls for Remembering<C> {
    fn check(&self, device: &PhysicalDevice, values: &[CapabilityValue]) -> Result<(), String> {
        self.inner.check(device, values)
    }

    fn set_many(
        &self,
        device: &PhysicalDevice,
        values: Vec<CapabilityValue>,
    ) -> Result<DeviceControls, String> {
        let k = key(device);
        let behind_receiver = self
            .last
            .lock()
            .unwrap()
            .get(&k)
            .is_some_and(|c| c.through_receiver);
        if behind_receiver {
            // One at a time, so changes made while it sleeps are queued like any other.
            let mut last = None;
            for value in values {
                last = Some(self.set(device, value)?);
            }
            return match last {
                Some(c) => Ok(c),
                None => self
                    .controls(device)?
                    .ok_or_else(|| "AnyGear can't change settings on this device yet.".into()),
            };
        }
        let updated = self.inner.set_many(device, values)?;
        if matches!(updated.state, ControlsState::Ready { .. }) {
            self.last.lock().unwrap().insert(k, updated.clone());
        }
        Ok(updated)
    }

    fn inputs(
        &self,
        device: &PhysicalDevice,
    ) -> Result<Option<crate::capability::LiveInputs>, String> {
        self.inner.inputs(device)
    }

    fn controls(&self, device: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
        let k = key(device);
        let Some(mut current) = self.inner.controls(device)? else {
            return Ok(None);
        };
        if current.state == ControlsState::NotResponding {
            // Asleep: show what we last knew, if anything.
            return Ok(Some(self.asleep_view(&k).unwrap_or(current)));
        }
        // Awake: apply anything queued while it slept, oldest first.
        let queued = self.pending.lock().unwrap().remove(&k).unwrap_or_default();
        for value in queued {
            match self.inner.set(device, value) {
                Ok(updated) => current = updated,
                Err(e) => eprintln!("anygear: a queued change couldn't be applied: {e}"),
            }
        }
        if matches!(current.state, ControlsState::Ready { .. }) {
            self.last.lock().unwrap().insert(k, current.clone());
        }
        Ok(Some(current))
    }

    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String> {
        let k = key(device);
        // Only wireless devices behind a receiver sleep. Asking a wired one whether it's awake
        // would mean reading every setting (a whole keyboard) before each change.
        let remembered = self
            .last
            .lock()
            .unwrap()
            .get(&k)
            .filter(|c| c.through_receiver)
            .cloned();
        if let Some(mut known) = remembered {
            // Only devices that can sleep need the check; ask whether it's awake.
            let awake = match self.inner.controls(device)? {
                Some(c) => c.state != ControlsState::NotResponding,
                None => true,
            };
            if !awake {
                let ControlsState::Ready { capabilities } = &mut known.state else {
                    return Err("AnyGear doesn't know this device's settings yet.".into());
                };
                apply_to(capabilities, value.clone())?;
                self.last.lock().unwrap().insert(k.clone(), known);
                let mut pending = self.pending.lock().unwrap();
                let queue = pending.entry(k.clone()).or_default();
                queue.retain(|v| !same_kind(v, &value));
                queue.push(value);
                drop(pending);
                return Ok(self.asleep_view(&k).expect("just stored"));
            }
        }
        let updated = self.inner.set(device, value)?;
        if matches!(updated.state, ControlsState::Ready { .. }) {
            self.last.lock().unwrap().insert(k, updated.clone());
        }
        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake mouse that can be put to sleep, recording what was written to it.
    struct FakeMouse {
        asleep: Mutex<bool>,
        dpi: Mutex<u16>,
        writes: Mutex<Vec<CapabilityValue>>,
    }

    impl FakeMouse {
        fn new() -> Self {
            Self {
                asleep: Mutex::new(false),
                dpi: Mutex::new(800),
                writes: Mutex::new(vec![]),
            }
        }
        fn view(&self) -> DeviceControls {
            let state = if *self.asleep.lock().unwrap() {
                ControlsState::NotResponding
            } else {
                ControlsState::Ready {
                    capabilities: vec![
                        CapabilityState::Dpi {
                            value: *self.dpi.lock().unwrap(),
                            choices: vec![400, 800, 1600],
                            changeable: true,
                        },
                        CapabilityState::OnboardMemory { enabled: false },
                    ],
                }
            };
            DeviceControls {
                name: "Mouse".into(),
                definition: "test".into(),
                kind: "mouse".into(),
                experimental: false,
                through_receiver: true,
                asleep: false,
                pending: vec![],
                state,
            }
        }
    }

    impl Controls for &FakeMouse {
        fn controls(&self, _d: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
            Ok(Some(self.view()))
        }
        fn set(
            &self,
            _d: &PhysicalDevice,
            value: CapabilityValue,
        ) -> Result<DeviceControls, String> {
            if *self.asleep.lock().unwrap() {
                return Err("not responding".into());
            }
            self.writes.lock().unwrap().push(value.clone());
            if let CapabilityValue::Dpi(d) = value {
                *self.dpi.lock().unwrap() = d;
            }
            Ok(self.view())
        }
    }

    fn device() -> PhysicalDevice {
        PhysicalDevice {
            vendor_id: 0x046d,
            product_id: 0xc547,
            manufacturer: None,
            product: None,
            interfaces: vec![],
        }
    }

    fn dpi_of(c: &DeviceControls) -> u16 {
        let ControlsState::Ready { capabilities } = &c.state else {
            panic!("not ready")
        };
        capabilities
            .iter()
            .find_map(|c| match c {
                CapabilityState::Dpi { value, .. } => Some(*value),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn asleep_device_keeps_showing_last_settings() {
        let mouse = FakeMouse::new();
        let layer = Remembering::new(&mouse);
        layer.controls(&device()).unwrap(); // seen awake once
        *mouse.asleep.lock().unwrap() = true;
        let view = layer.controls(&device()).unwrap().unwrap();
        assert!(view.asleep);
        assert_eq!(dpi_of(&view), 800);
    }

    #[test]
    fn never_seen_awake_stays_not_responding() {
        let mouse = FakeMouse::new();
        *mouse.asleep.lock().unwrap() = true;
        let layer = Remembering::new(&mouse);
        assert_eq!(
            layer.controls(&device()).unwrap().unwrap().state,
            ControlsState::NotResponding
        );
    }

    #[test]
    fn changes_while_asleep_are_queued_then_applied_on_wake() {
        let mouse = FakeMouse::new();
        let layer = Remembering::new(&mouse);
        layer.controls(&device()).unwrap();
        *mouse.asleep.lock().unwrap() = true;

        let view = layer.set(&device(), CapabilityValue::Dpi(400)).unwrap();
        let view = layer
            .set(&device(), CapabilityValue::Dpi(1600))
            .unwrap_or(view);
        assert!(view.asleep);
        assert_eq!(dpi_of(&view), 1600, "shows the queued value");
        assert_eq!(
            view.pending,
            vec![CapabilityValue::Dpi(1600)],
            "later change replaces earlier one"
        );
        assert!(
            mouse.writes.lock().unwrap().is_empty(),
            "nothing sent while asleep"
        );

        *mouse.asleep.lock().unwrap() = false;
        let view = layer.controls(&device()).unwrap().unwrap();
        assert!(!view.asleep);
        assert!(view.pending.is_empty());
        assert_eq!(dpi_of(&view), 1600);
        assert_eq!(
            *mouse.writes.lock().unwrap(),
            vec![CapabilityValue::Dpi(1600)]
        );
    }

    #[test]
    fn invalid_change_while_asleep_is_refused_not_queued() {
        let mouse = FakeMouse::new();
        let layer = Remembering::new(&mouse);
        layer.controls(&device()).unwrap();
        *mouse.asleep.lock().unwrap() = true;
        assert!(layer.set(&device(), CapabilityValue::Dpi(1234)).is_err());
        assert!(layer
            .controls(&device())
            .unwrap()
            .unwrap()
            .pending
            .is_empty());
    }

    #[test]
    fn onboard_memory_locks_queued_dpi_changes() {
        let mouse = FakeMouse::new();
        let layer = Remembering::new(&mouse);
        layer.controls(&device()).unwrap();
        *mouse.asleep.lock().unwrap() = true;
        layer
            .set(&device(), CapabilityValue::OnboardMemory(true))
            .unwrap();
        assert!(layer
            .set(&device(), CapabilityValue::Dpi(400))
            .unwrap_err()
            .contains("Onboard memory"));
    }
}
