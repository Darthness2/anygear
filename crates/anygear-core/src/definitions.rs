//! Device definitions: data files saying which devices AnyGear may change, through which
//! protocol family, and within which limits. They can only switch on capabilities a family
//! driver implements; they can never carry raw bytes to send.
//!
//! Definitions are bundled into each release from the top-level `definitions/` directory.

use serde::Deserialize;

use crate::capability::{CapabilityState, CapabilityValue};

/// Every bundled definition file. A test checks this matches the `definitions/` directory.
const BUNDLED: &[(&str, &str)] = &[
    (
        "logitech-g-pro-x-superlight.toml",
        include_str!("../../../definitions/logitech-g-pro-x-superlight.toml"),
    ),
    (
        "logitech-g29.toml",
        include_str!("../../../definitions/logitech-g29.toml"),
    ),
];

pub const FAMILIES: &[&str] = &["logitech-hidpp20", "logitech-wheel"];
pub const CAPABILITIES: &[&str] = &[
    "battery",
    "dpi",
    "polling_rate",
    "onboard_memory",
    "wheel_range",
    "wheel_centering",
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Experimental,
    Confirmed,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Match {
    pub vendor_id: u16,
    /// For a device plugged in directly.
    pub product_id: Option<u16>,
    /// For a device reached through a wireless receiver.
    pub wireless_id: Option<u16>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub min: u16,
    pub max: u16,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub family: String,
    pub status: Status,
    pub capabilities: Vec<String>,
    #[serde(rename = "match")]
    pub matches: Vec<Match>,
    pub dpi: Option<Range>,
    pub wheel_range: Option<Range>,
}

impl Definition {
    fn allows_name(&self, name: &str) -> bool {
        self.capabilities.iter().any(|c| c == name)
    }

    /// Whether this definition lets the given state be shown.
    pub fn allows_state(&self, state: &CapabilityState) -> bool {
        self.allows_name(match state {
            CapabilityState::Battery { .. } => "battery",
            CapabilityState::Dpi { .. } => "dpi",
            CapabilityState::PollingRate { .. } => "polling_rate",
            CapabilityState::OnboardMemory { .. } => "onboard_memory",
            CapabilityState::WheelRange { .. } => "wheel_range",
            CapabilityState::WheelCentering { .. } => "wheel_centering",
        })
    }

    /// Whether this definition lets the given change be made.
    pub fn allows_value(&self, value: &CapabilityValue) -> bool {
        match value {
            CapabilityValue::Dpi(dpi) => {
                self.allows_name("dpi")
                    && self
                        .dpi
                        .as_ref()
                        .is_none_or(|r| (r.min..=r.max).contains(dpi))
            }
            CapabilityValue::PollingRate(_) => self.allows_name("polling_rate"),
            CapabilityValue::OnboardMemory(_) => self.allows_name("onboard_memory"),
            CapabilityValue::WheelRange(degrees) => {
                self.allows_name("wheel_range")
                    && self
                        .wheel_range
                        .as_ref()
                        .is_some_and(|r| (r.min..=r.max).contains(degrees))
            }
            CapabilityValue::WheelCentering(percent) => {
                self.allows_name("wheel_centering") && *percent <= 100
            }
        }
    }
}

fn parse(name: &str, text: &str) -> Result<Definition, String> {
    let def: Definition = toml::from_str(text).map_err(|e| format!("{name}: {e}"))?;
    if !FAMILIES.contains(&def.family.as_str()) {
        return Err(format!("{name}: unknown family {}", def.family));
    }
    if let Some(bad) = def
        .capabilities
        .iter()
        .find(|c| !CAPABILITIES.contains(&c.as_str()))
    {
        return Err(format!("{name}: unknown capability {bad}"));
    }
    if def.matches.is_empty()
        || def
            .matches
            .iter()
            .any(|m| m.product_id.is_none() == m.wireless_id.is_none())
    {
        return Err(format!(
            "{name}: each match needs exactly one of product_id or wireless_id"
        ));
    }
    Ok(def)
}

/// All bundled definitions. An invalid file is skipped (and fails the test suite).
pub fn all() -> Vec<Definition> {
    BUNDLED
        .iter()
        .filter_map(|(name, text)| match parse(name, text) {
            Ok(def) => Some(def),
            Err(e) => {
                eprintln!("anygear: skipping definition {e}");
                None
            }
        })
        .collect()
}

pub fn for_wired(vendor_id: u16, product_id: u16) -> Option<Definition> {
    all().into_iter().find(|d| {
        d.matches
            .iter()
            .any(|m| m.vendor_id == vendor_id && m.product_id == Some(product_id))
    })
}

pub fn for_wireless(vendor_id: u16, wireless_id: u16) -> Option<Definition> {
    all().into_iter().find(|d| {
        d.matches
            .iter()
            .any(|m| m.vendor_id == vendor_id && m.wireless_id == Some(wireless_id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_definition_file_is_bundled_and_valid() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../definitions");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".toml"))
            .collect();
        on_disk.sort();
        let mut bundled: Vec<String> = BUNDLED.iter().map(|(n, _)| n.to_string()).collect();
        bundled.sort();
        assert_eq!(on_disk, bundled, "add new definition files to BUNDLED");
        for (name, text) in BUNDLED {
            let def = parse(name, text).unwrap();
            assert_eq!(
                format!("{}.toml", def.id),
                *name,
                "file name must be the id"
            );
        }
    }

    #[test]
    fn superlight_matches_its_wireless_id() {
        let def = for_wireless(0x046d, 0x4093).unwrap();
        assert_eq!(def.name, "Logitech G Pro X Superlight");
        assert!(for_wireless(0x046d, 0x1234).is_none());
        assert!(for_wired(0x046d, 0x4093).is_none());
    }

    #[test]
    fn limits_are_enforced() {
        let def = for_wireless(0x046d, 0x4093).unwrap();
        assert!(def.allows_value(&CapabilityValue::Dpi(800)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(30000)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(50)));
    }

    #[test]
    fn g29_matches_and_limits_range() {
        let def = for_wired(0x046d, 0xc24f).unwrap();
        assert_eq!(def.family, "logitech-wheel");
        assert!(def.allows_value(&CapabilityValue::WheelRange(900)));
        assert!(def.allows_value(&CapabilityValue::WheelRange(40)));
        assert!(!def.allows_value(&CapabilityValue::WheelRange(1080)));
        assert!(!def.allows_value(&CapabilityValue::WheelRange(30)));
        assert!(def.allows_value(&CapabilityValue::WheelCentering(0)));
        assert!(!def.allows_value(&CapabilityValue::WheelCentering(101)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(800)));
    }

    #[test]
    fn rejects_bad_files() {
        let base = "id='x'\nname='X'\nkind='mouse'\nfamily='logitech-hidpp20'\nstatus='experimental'\ncapabilities=['dpi']\n";
        assert!(parse(
            "x",
            &format!("{base}[[match]]\nvendor_id=1\nproduct_id=2\n")
        )
        .is_ok());
        assert!(parse("x", base).is_err(), "no match");
        assert!(
            parse("x", &format!("{base}[[match]]\nvendor_id=1\n")).is_err(),
            "neither id"
        );
        assert!(
            parse(
                "x",
                &format!("{base}raw_bytes=[1,2]\n[[match]]\nvendor_id=1\nproduct_id=2\n")
            )
            .is_err(),
            "raw bytes are not a field"
        );
        let bad_family = base.replace("logitech-hidpp20", "anything");
        assert!(parse(
            "x",
            &format!("{bad_family}[[match]]\nvendor_id=1\nproduct_id=2\n")
        )
        .is_err());
    }
}
