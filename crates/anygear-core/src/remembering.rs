//! Keeps a device usable while it sleeps.
//!
//! Wireless mice fall asleep within a minute of not moving, for example while someone types.
//! This layer remembers each device's last known settings, keeps showing them while it sleeps,
//! and queues changes made in the meantime. Queued changes are checked against what the device
//! last reported and are applied, in order, the next time it answers.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::capability::{
    ButtonAction, CapabilityState, CapabilityValue, ControlsState, DeviceControls,
};
use crate::controls::Controls;
use crate::device::PhysicalDevice;
use crate::logitech_onboard;

pub struct Remembering<C: Controls> {
    inner: C,
    last: Mutex<HashMap<String, DeviceControls>>,
    pending: Mutex<HashMap<String, Vec<CapabilityValue>>>,
}

fn key(d: &PhysicalDevice) -> String {
    format!("{:04x}:{:04x}", d.vendor_id, d.product_id)
}

/// Whether a later queued change replaces an earlier one: the same setting, and for buttons the
/// same button.
fn same_kind(a: &CapabilityValue, b: &CapabilityValue) -> bool {
    match (a, b) {
        (
            CapabilityValue::MouseButton { button: x, .. },
            CapabilityValue::MouseButton { button: y, .. },
        )
        | (
            CapabilityValue::ClickFeel { button: x, .. },
            CapabilityValue::ClickFeel { button: y, .. },
        ) => x == y,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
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
            *hz = Some(rate);
        }
        CapabilityValue::OnboardMemory(on) => {
            // With onboard memory on, the polling rate is changed in the saved profile, when
            // AnyGear can read it.
            let profile = caps
                .iter()
                .any(|c| matches!(c, CapabilityState::MouseButtons { .. }));
            let Some(CapabilityState::OnboardMemory { enabled }) = caps
                .iter_mut()
                .find(|c| matches!(c, CapabilityState::OnboardMemory { .. }))
            else {
                return Err(refused());
            };
            *enabled = on;
            for cap in caps.iter_mut() {
                match cap {
                    CapabilityState::Dpi { changeable, .. } => *changeable = !on,
                    CapabilityState::PollingRate { changeable, .. } => *changeable = !on || profile,
                    _ => {}
                }
            }
        }
        CapabilityValue::DpiStages {
            stages: new,
            default: new_default,
            shift: new_shift,
        } => {
            let Some(CapabilityState::DpiStages {
                stages,
                default,
                shift,
                min,
                max,
                step,
                ..
            }) = caps
                .iter_mut()
                .find(|c| matches!(c, CapabilityState::DpiStages { .. }))
            else {
                return Err(refused());
            };
            let n = new.len();
            let fits =
                |d: &u16| (*min..=*max).contains(d) && (d - *min).is_multiple_of((*step).max(1));
            if !(1..=5).contains(&n)
                || usize::from(new_default) >= n
                || usize::from(new_shift) >= n
                || !new.iter().all(fits)
            {
                return Err(refused());
            }
            *stages = new;
            *default = new_default;
            *shift = new_shift;
        }
        CapabilityValue::MouseButton { button, action } => {
            let Some(CapabilityState::MouseButtons { buttons }) = caps
                .iter_mut()
                .find(|c| matches!(c, CapabilityState::MouseButtons { .. }))
            else {
                return Err(refused());
            };
            if !logitech_onboard::action_allowed(action) {
                return Err(refused());
            }
            let Some(slot) = buttons.get_mut(usize::from(button)) else {
                return Err(refused());
            };
            let before = slot.action;
            slot.action = action;
            if !buttons
                .iter()
                .any(|b| b.action == ButtonAction::Mouse { button: 1 })
            {
                buttons[usize::from(button)].action = before;
                return Err(
                    "One button has to stay the left click, or the mouse couldn't click anything."
                        .into(),
                );
            }
        }
        CapabilityValue::ClickFeel {
            button,
            actuation,
            rapid_trigger,
            haptics,
        } => {
            let Some(CapabilityState::ClickFeel {
                buttons,
                actuation_max,
                rapid_trigger_max,
                haptics_max,
            }) = caps
                .iter_mut()
                .find(|c| matches!(c, CapabilityState::ClickFeel { .. }))
            else {
                return Err(refused());
            };
            let Some(b) = buttons.get_mut(usize::from(button)) else {
                return Err(refused());
            };
            if !(1..=*actuation_max).contains(&actuation)
                || !(1..=*rapid_trigger_max).contains(&rapid_trigger)
                || haptics > *haptics_max
            {
                return Err(refused());
            }
            b.actuation = actuation;
            b.rapid_trigger = rapid_trigger;
            b.haptics = haptics;
        }
        CapabilityValue::WheelRange(_)
        | CapabilityValue::WheelCentering(_)
        | CapabilityValue::FfbStrength(_)
        | CapabilityValue::WheelTuning { .. }
        | CapabilityValue::FfbCurve(_)
        | CapabilityValue::PedalRange(_)
        | CapabilityValue::RimLights(_)
        | CapabilityValue::Sidetone(_)
        | CapabilityValue::Equalizer(_)
        | CapabilityValue::AutoOff(_)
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
        | CapabilityValue::Debounce(_)
        | CapabilityValue::KeyMap { .. }
        | CapabilityValue::LayoutOptions(_) => {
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
    fn restarts(&self, device: &PhysicalDevice, value: &CapabilityValue) -> bool {
        self.inner.restarts(device, value)
    }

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

    fn lights(&self, device: &PhysicalDevice, count: u8) -> Result<(), String> {
        self.inner.lights(device, count)
    }

    fn wheel_action(
        &self,
        device: &PhysicalDevice,
        action: crate::moza::Action,
    ) -> Result<(), String> {
        self.inner.wheel_action(device, action)
    }

    fn screen(&self, device: &PhysicalDevice, picture: &[u8]) -> Result<(), String> {
        self.inner.screen(device, picture)
    }

    // Measuring force feedback goes straight to the wheel. Without these the trait's defaults
    // answered "can't measure" for every wheel (0.8.1).
    fn ffb_begin(&self, device: &PhysicalDevice) -> Result<(), String> {
        self.inner.ffb_begin(device)
    }

    fn ffb_step(&self, device: &PhysicalDevice, level: f32) -> Result<crate::ffb::Step, String> {
        self.inner.ffb_step(device, level)
    }

    fn ffb_end(&self, device: &PhysicalDevice) -> Result<bool, String> {
        self.inner.ffb_end(device)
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
    use crate::capability::MouseButton;

    fn mouse_profile() -> Vec<CapabilityState> {
        let button = |name: &str, n: u8| MouseButton {
            name: name.into(),
            action: ButtonAction::Mouse { button: n },
        };
        vec![
            CapabilityState::DpiStages {
                stages: vec![400, 800],
                default: 0,
                shift: 0,
                min: 100,
                max: 25600,
                step: 50,
                choices: Vec::new(),
                fixed: false,
            },
            CapabilityState::MouseButtons {
                buttons: vec![button("Left", 1), button("Right", 2)],
            },
        ]
    }

    #[test]
    fn queued_steps_and_buttons_are_checked() {
        let mut caps = mouse_profile();
        let stages = |stages: Vec<u16>| CapabilityValue::DpiStages {
            stages,
            default: 0,
            shift: 0,
        };
        assert!(apply_to(&mut caps, stages(vec![800, 1650])).is_ok());
        assert!(
            apply_to(&mut caps, stages(vec![825])).is_err(),
            "off the steps"
        );
        assert!(apply_to(&mut caps, stages(vec![])).is_err());
        assert!(apply_to(&mut caps, stages(vec![100; 6])).is_err());

        let set =
            |button: u8, action: ButtonAction| CapabilityValue::MouseButton { button, action };
        let lost = apply_to(&mut caps, set(0, ButtonAction::Mouse { button: 2 })).unwrap_err();
        assert!(lost.contains("left click"));
        let CapabilityState::MouseButtons { buttons } = &caps[1] else {
            panic!()
        };
        assert_eq!(
            buttons[0].action,
            ButtonAction::Mouse { button: 1 },
            "put back"
        );
        assert!(apply_to(&mut caps, set(1, ButtonAction::Mouse { button: 1 })).is_ok());
        assert!(apply_to(&mut caps, set(0, ButtonAction::Off)).is_ok());
        assert!(
            apply_to(&mut caps, set(2, ButtonAction::Off)).is_err(),
            "no such button"
        );
        assert!(apply_to(&mut caps, set(0, ButtonAction::Other)).is_err());
    }

    #[test]
    fn queued_changes_to_different_buttons_are_both_kept() {
        let a = CapabilityValue::MouseButton {
            button: 0,
            action: ButtonAction::Off,
        };
        let b = CapabilityValue::MouseButton {
            button: 1,
            action: ButtonAction::Off,
        };
        assert!(!same_kind(&a, &b));
        assert!(same_kind(&a, &a.clone()));
        assert!(same_kind(
            &CapabilityValue::Dpi(400),
            &CapabilityValue::Dpi(800)
        ));
    }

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
                untested: false,
                through_receiver: true,
                asleep: false,
                pending: vec![],
                evidence: None,
                notice: None,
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
    fn device_only_calls_reach_the_device() {
        struct Wheel;
        impl Controls for Wheel {
            fn controls(&self, _d: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
                Ok(None)
            }
            fn set(
                &self,
                _d: &PhysicalDevice,
                _v: CapabilityValue,
            ) -> Result<DeviceControls, String> {
                Err("no".into())
            }
            fn lights(&self, _d: &PhysicalDevice, _count: u8) -> Result<(), String> {
                Ok(())
            }
            fn ffb_begin(&self, _d: &PhysicalDevice) -> Result<(), String> {
                Ok(())
            }
            fn ffb_step(
                &self,
                _d: &PhysicalDevice,
                level: f32,
            ) -> Result<crate::ffb::Step, String> {
                Ok(crate::ffb::Step {
                    level,
                    moved: 7.0,
                    clipped: false,
                })
            }
            fn ffb_end(&self, _d: &PhysicalDevice) -> Result<bool, String> {
                Ok(true)
            }
        }
        let layer = Remembering::new(Wheel);
        assert_eq!(layer.lights(&device(), 3), Ok(()));
        assert_eq!(layer.ffb_begin(&device()), Ok(()));
        assert_eq!(layer.ffb_step(&device(), 0.5).unwrap().moved, 7.0);
        assert_eq!(layer.ffb_end(&device()), Ok(true));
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
