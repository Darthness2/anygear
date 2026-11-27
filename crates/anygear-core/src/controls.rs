//! Turning a connected device into the controls the app shows, and applying changes.
//!
//! The service writes only to devices that match a bundled definition, and only changes that
//! definition allows.

use crate::capability::{CapabilityValue, ControlsState, DeviceControls};
use crate::definitions::{self, Definition};
use crate::device::PhysicalDevice;
use crate::hidpp::{self, Hidpp, HidppError};
use crate::logitech;
use crate::transport::HidTransport;

pub trait Controls: Send + Sync {
    /// The device's controls, or `None` when AnyGear has no definition for it.
    fn controls(&self, device: &PhysicalDevice) -> Result<Option<DeviceControls>, String>;
    /// Applies a change and returns the controls as they are afterwards.
    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String>;
}

const LOGITECH: u16 = 0x046d;

/// The real implementation, talking to hardware.
#[derive(Debug, Default, Clone, Copy)]
pub struct HidControls;

fn has_hidpp(device: &PhysicalDevice) -> bool {
    device
        .interfaces
        .iter()
        .any(|i| i.usage_page == 0xff00 && (i.usage == 1 || i.usage == 2))
}

/// Opens the device and finds which definition applies and at which HID++ device index.
fn resolve(device: &PhysicalDevice) -> Result<Option<(Definition, Hidpp<HidTransport>)>, String> {
    if device.vendor_id != LOGITECH || !has_hidpp(device) {
        return Ok(None);
    }
    let wired = definitions::for_wired(device.vendor_id, device.product_id);
    let transport = HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
    if let Some(def) = wired {
        return Ok(Some((def, Hidpp::new(transport, hidpp::WIRED))));
    }
    // Perhaps a receiver: look at what is paired to it.
    let paired = hidpp::receiver_paired_wpids(&transport).map_err(|e| e.to_string())?;
    for (slot, wpid) in paired {
        if let Some(def) = definitions::for_wireless(device.vendor_id, wpid) {
            return Ok(Some((def, Hidpp::new(transport, slot))));
        }
    }
    Ok(None)
}

fn read(def: &Definition, dev: &mut Hidpp<HidTransport>) -> Result<DeviceControls, String> {
    let state = match logitech::read_all(dev) {
        Ok(caps) => ControlsState::Ready {
            capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
        },
        Err(HidppError::NotResponding) => ControlsState::NotResponding,
        Err(e) => return Err(e.to_string()),
    };
    Ok(DeviceControls {
        name: def.name.clone(),
        definition: def.id.clone(),
        experimental: def.status == definitions::Status::Experimental,
        state,
    })
}

impl Controls for HidControls {
    fn controls(&self, device: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
        let Some((def, mut dev)) = resolve(device)? else {
            return Ok(None);
        };
        read(&def, &mut dev).map(Some)
    }

    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String> {
        let Some((def, mut dev)) = resolve(device)? else {
            return Err("AnyGear can't change settings on this device yet.".into());
        };
        if !def.allows_value(&value) {
            return Err("That setting or value isn't allowed for this device.".into());
        }
        logitech::apply(&mut dev, value).map_err(|e| capitalise(&e.to_string()))?;
        read(&def, &mut dev)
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
