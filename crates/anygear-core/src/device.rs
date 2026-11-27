//! What a connected device looks like to AnyGear.
//!
//! The operating system reports one entry per HID interface, and a single mouse or keyboard
//! usually has several. [`group_devices`] folds those entries into one [`PhysicalDevice`] each.
//!
//! Serial numbers are deliberately absent from every type here: these types cross the IPC
//! boundary and end up in device reports.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One HID interface exactly as the operating system lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterfaceInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    /// Opaque, OS-specific identifier used to open the interface later.
    pub path: String,
}

/// One interface of a [`PhysicalDevice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInterface {
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub path: String,
}

/// A device as a person thinks of it: one mouse, one keyboard, one wheel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub interfaces: Vec<DeviceInterface>,
}

impl PhysicalDevice {
    /// The name to show a person. Devices that report no product string are still listed.
    pub fn display_name(&self) -> String {
        self.product
            .clone()
            .unwrap_or_else(|| "Unknown device".to_string())
    }
}

/// A string a device reported, or `None` if it is missing or blank.
fn meaningful(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Groups interfaces by vendor and product ID.
///
/// The result does not depend on the order of the input: devices are sorted by
/// `(vendor_id, product_id)` and each device's interfaces by
/// `(interface_number, usage_page, usage, path)`.
pub fn group_devices(interfaces: &[InterfaceInfo]) -> Vec<PhysicalDevice> {
    let mut groups: BTreeMap<(u16, u16), Vec<&InterfaceInfo>> = BTreeMap::new();
    for interface in interfaces {
        groups
            .entry((interface.vendor_id, interface.product_id))
            .or_default()
            .push(interface);
    }

    groups
        .into_iter()
        .map(|((vendor_id, product_id), mut members)| {
            members.sort_by(|a, b| {
                (a.interface_number, a.usage_page, a.usage, &a.path).cmp(&(
                    b.interface_number,
                    b.usage_page,
                    b.usage,
                    &b.path,
                ))
            });
            PhysicalDevice {
                vendor_id,
                product_id,
                manufacturer: members.iter().find_map(|i| meaningful(&i.manufacturer)),
                product: members.iter().find_map(|i| meaningful(&i.product)),
                interfaces: members
                    .iter()
                    .map(|i| DeviceInterface {
                        usage_page: i.usage_page,
                        usage: i.usage,
                        interface_number: i.interface_number,
                        path: i.path.clone(),
                    })
                    .collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(vid: u16, pid: u16, number: i32, product: Option<&str>) -> InterfaceInfo {
        InterfaceInfo {
            vendor_id: vid,
            product_id: pid,
            manufacturer: Some("Logitech".to_string()),
            product: product.map(str::to_string),
            usage_page: 0xff00,
            usage: 1,
            interface_number: number,
            path: format!("path-{vid:04x}-{pid:04x}-{number}"),
        }
    }

    #[test]
    fn groups_interfaces_of_one_device() {
        let input = [
            interface(0x046d, 0xc547, 0, Some("USB Receiver")),
            interface(0x046d, 0xc547, 1, Some("USB Receiver")),
            interface(0x046d, 0xc547, 2, Some("USB Receiver")),
        ];
        let devices = group_devices(&input);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].interfaces.len(), 3);
        assert_eq!(devices[0].product.as_deref(), Some("USB Receiver"));
    }

    #[test]
    fn separates_different_products() {
        let input = [
            interface(0x046d, 0xc547, 0, Some("USB Receiver")),
            interface(0x046d, 0xc24f, 0, Some("G29 Driving Force Racing Wheel")),
        ];
        let devices = group_devices(&input);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].product_id, 0xc24f);
        assert_eq!(devices[1].product_id, 0xc547);
    }

    #[test]
    fn takes_first_non_empty_strings() {
        let input = [
            interface(0x046d, 0xc24f, 0, None),
            interface(0x046d, 0xc24f, 1, Some("  ")),
            interface(0x046d, 0xc24f, 2, Some("G29")),
        ];
        let devices = group_devices(&input);
        assert_eq!(devices[0].product.as_deref(), Some("G29"));
    }

    #[test]
    fn output_is_order_independent() {
        let mut input = vec![
            interface(0x046d, 0xc547, 2, Some("USB Receiver")),
            interface(0x258a, 0x0049, 0, Some("Gaming Keyboard")),
            interface(0x046d, 0xc547, 0, Some("USB Receiver")),
            interface(0x046d, 0xc24f, 0, Some("G29")),
        ];
        let forwards = group_devices(&input);
        input.reverse();
        assert_eq!(group_devices(&input), forwards);
    }

    #[test]
    fn display_name_falls_back() {
        let mut nameless = interface(0x1234, 0x5678, 0, None);
        nameless.manufacturer = None;
        let devices = group_devices(&[nameless]);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].display_name(), "Unknown device");
        assert_eq!(devices[0].manufacturer, None);
    }

    #[test]
    fn empty_input_gives_empty_output() {
        assert!(group_devices(&[]).is_empty());
    }
}
