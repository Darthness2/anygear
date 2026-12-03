//! Finding the HID interfaces connected to this machine.
//!
//! Discovery only enumerates. It never opens a device and never sends anything to one.

use crate::device::InterfaceInfo;

#[derive(thiserror::Error, Debug)]
pub enum DiscoveryError {
    #[error("HID backend error: {0}")]
    Backend(String),
}

/// A source of connected HID interfaces.
pub trait Discovery: Send + Sync {
    fn enumerate(&self) -> Result<Vec<InterfaceInfo>, DiscoveryError>;
}

/// The real thing: asks the operating system through `hidapi` (in the browser, the page lists
/// the devices the person has let this site use).
///
/// A fresh `HidApi` is created per call, so each call sees the devices connected right now.
#[derive(Debug, Default, Clone, Copy)]
pub struct HidDiscovery;

#[cfg(target_arch = "wasm32")]
impl Discovery for HidDiscovery {
    fn enumerate(&self) -> Result<Vec<InterfaceInfo>, DiscoveryError> {
        // SAFETY: the page writes at most `cap` bytes into the buffer.
        let json = crate::web::fetch(|out, cap| unsafe { crate::web::hid_list(out, cap) })
            .ok_or_else(|| DiscoveryError::Backend(crate::web::error().to_string()))?;
        serde_json::from_slice(&json).map_err(|e| DiscoveryError::Backend(e.to_string()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Discovery for HidDiscovery {
    fn enumerate(&self) -> Result<Vec<InterfaceInfo>, DiscoveryError> {
        let api = hidapi::HidApi::new().map_err(|e| DiscoveryError::Backend(e.to_string()))?;
        Ok(api
            .device_list()
            .map(|device| InterfaceInfo {
                vendor_id: device.vendor_id(),
                product_id: device.product_id(),
                manufacturer: device.manufacturer_string().map(str::to_string),
                product: device.product_string().map(str::to_string),
                usage_page: device.usage_page(),
                usage: device.usage(),
                interface_number: device.interface_number(),
                path: device.path().to_string_lossy().into_owned(),
                // The serial number is deliberately not read.
            })
            .collect())
    }
}

/// A fixed list of interfaces, for tests.
#[derive(Debug, Default, Clone)]
pub struct MockDiscovery(pub Vec<InterfaceInfo>);

impl Discovery for MockDiscovery {
    fn enumerate(&self) -> Result<Vec<InterfaceInfo>, DiscoveryError> {
        Ok(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_returns_its_interfaces() {
        let interface = InterfaceInfo {
            vendor_id: 0x046d,
            product_id: 0xc547,
            manufacturer: Some("Logitech".to_string()),
            product: Some("USB Receiver".to_string()),
            usage_page: 0xff00,
            usage: 1,
            interface_number: 2,
            path: "mock".to_string(),
        };
        let mock = MockDiscovery(vec![interface.clone()]);
        assert_eq!(mock.enumerate().unwrap(), vec![interface]);
    }
}
