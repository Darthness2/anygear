//! Answers to device and profile requests, shared by the background service (`anygeard`) and
//! the browser version on the website, so both check and change devices the same way.
//!
//! Errors are JSON-RPC codes with a message written for people; the codes are the same numbers
//! `anygear-ipc` uses.

use std::sync::Mutex;

use serde::Deserialize;
use serde_json::Value;

use crate::capability::{CapabilityState, CapabilityValue, ControlsState, DeviceControls};
use crate::controls::Controls;
use crate::device::{group_devices, PhysicalDevice};
use crate::discovery::Discovery;
use crate::profiles::{self, Profile, ProfileList, Profiles};
use crate::store::device_key;

pub const METHOD_NOT_FOUND: i32 = -32601;
pub const INVALID_PARAMS: i32 = -32602;
pub const INTERNAL_ERROR: i32 = -32603;
pub const DEVICE_ERROR: i32 = -32000;
pub const DEVICE_NOT_FOUND: i32 = -32001;

/// A JSON-RPC error code and a message for people.
pub type Failure = (i32, String);

/// Identifies a connected device in `device.*` and `profiles.*` requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct DeviceRef {
    pub vendor_id: u16,
    pub product_id: u16,
}

#[derive(Deserialize)]
pub struct ProfileParams {
    #[serde(flatten)]
    pub device: DeviceRef,
    #[serde(default)]
    pub name: String,
    /// The new name, for `profiles.rename`.
    #[serde(default)]
    pub to: String,
    /// The profile to add, for `profiles.import`.
    #[serde(default)]
    pub profile: Option<Profile>,
}

#[derive(Deserialize)]
struct SetParams {
    #[serde(flatten)]
    device: DeviceRef,
    value: CapabilityValue,
}

#[derive(Deserialize)]
struct LightsParams {
    #[serde(flatten)]
    device: DeviceRef,
    count: u8,
}

/// What `profiles.apply` returns: the device as it is now, and its profiles.
#[derive(serde::Serialize)]
struct Applied {
    controls: DeviceControls,
    profiles: ProfileList,
}

/// What answers requests: where devices are found, how they are read and changed, and where
/// profiles are kept.
pub struct Service<'a> {
    pub discovery: &'a dyn Discovery,
    pub controls: &'a dyn Controls,
    pub profiles: &'a Profiles,
    /// One device conversation at a time, so two requests never interleave reports.
    pub device_lock: &'a Mutex<()>,
}

fn io_error(e: std::io::Error) -> Failure {
    if e.kind() == std::io::ErrorKind::InvalidInput {
        (DEVICE_ERROR, e.to_string())
    } else {
        (DEVICE_ERROR, format!("AnyGear couldn't save profiles: {e}"))
    }
}

fn capabilities(c: &DeviceControls) -> &[CapabilityState] {
    match &c.state {
        ControlsState::Ready { capabilities } => capabilities,
        ControlsState::NotResponding => &[],
    }
}

fn to_value<T: serde::Serialize>(value: T) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|e| (INTERNAL_ERROR, e.to_string()))
}

fn params<T: serde::de::DeserializeOwned>(params: Value, expected: &str) -> Result<T, Failure> {
    serde_json::from_value(params).map_err(|_| (INVALID_PARAMS, format!("expected {expected}")))
}

impl Service<'_> {
    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.device_lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Every connected device, as people think of them.
    pub fn devices(&self) -> Result<Vec<PhysicalDevice>, Failure> {
        self.discovery
            .enumerate()
            .map(|interfaces| group_devices(&interfaces))
            .map_err(|e| (INTERNAL_ERROR, e.to_string()))
    }

    pub fn find(&self, device: DeviceRef) -> Result<PhysicalDevice, Failure> {
        self.devices()?
            .into_iter()
            .find(|d| d.vendor_id == device.vendor_id && d.product_id == device.product_id)
            .ok_or_else(|| {
                (
                    DEVICE_NOT_FOUND,
                    "That device isn't connected any more.".to_string(),
                )
            })
    }

    /// The device's settings, or `None` when AnyGear has no definition for it.
    pub fn controls(&self, device: DeviceRef) -> Result<Option<DeviceControls>, Failure> {
        let found = self.find(device)?;
        let _guard = self.lock();
        self.controls
            .controls(&found)
            .map_err(|e| (DEVICE_ERROR, e))
    }

    /// Makes one change and returns the device as it is afterwards.
    pub fn set(
        &self,
        device: DeviceRef,
        value: CapabilityValue,
    ) -> Result<DeviceControls, Failure> {
        let found = self.find(device)?;
        let _guard = self.lock();
        let result = self
            .controls
            .set(&found, value)
            .map_err(|e| (DEVICE_ERROR, e));
        // Even a failed change may have changed something; never claim a match.
        let _ = self
            .profiles
            .mark_changed(&device_key(found.vendor_id, found.product_id));
        result
    }

    /// The device's settings right now; an error when they can't be read.
    fn current(&self, found: &PhysicalDevice) -> Result<DeviceControls, Failure> {
        match self
            .controls
            .controls(found)
            .map_err(|e| (DEVICE_ERROR, e))?
        {
            Some(c) if matches!(c.state, ControlsState::Ready { .. }) => Ok(c),
            Some(_) => Err((
                DEVICE_ERROR,
                "The device isn't answering. Wake it up, then try again.".into(),
            )),
            None => Err((
                DEVICE_ERROR,
                "AnyGear can't change settings on this device yet.".into(),
            )),
        }
    }

    /// Answers `profiles.*`.
    pub fn profiles(&self, method: &str, p: ProfileParams) -> Result<Value, Failure> {
        let key = device_key(p.device.vendor_id, p.device.product_id);
        let list = || to_value(self.profiles.list(&key));
        match method {
            "profiles.list" => list(),
            "profiles.save" => {
                let found = self.find(p.device)?;
                let _guard = self.lock();
                let now = self.current(&found)?;
                self.profiles
                    .save(
                        Profile {
                            format: profiles::FORMAT,
                            name: p.name,
                            device: key.clone(),
                            saved_at: profiles::now(),
                            values: profiles::snapshot(capabilities(&now)),
                        },
                        true,
                    )
                    .map_err(io_error)?;
                list()
            }
            "profiles.apply" => {
                let profile = self
                    .profiles
                    .get(&key, &p.name)
                    .ok_or((DEVICE_ERROR, "That profile doesn't exist.".to_string()))?;
                let found = self.find(p.device)?;
                let _guard = self.lock();
                let now = self.current(&found)?;
                let changes = profiles::diff(capabilities(&now), &profile.values);
                let controls = if changes.is_empty() {
                    now
                } else {
                    match self.controls.set_many(&found, changes) {
                        Ok(c) => c,
                        Err(e) => {
                            let _ = self.profiles.mark_changed(&key);
                            return Err((DEVICE_ERROR, e));
                        }
                    }
                };
                self.profiles
                    .set_active(&key, &profile.name)
                    .map_err(io_error)?;
                to_value(Applied {
                    controls,
                    profiles: self.profiles.list(&key),
                })
            }
            "profiles.rename" => {
                self.profiles
                    .rename(&key, &p.name, &p.to)
                    .map_err(io_error)?;
                list()
            }
            "profiles.delete" => {
                self.profiles.delete(&key, &p.name).map_err(io_error)?;
                list()
            }
            "profiles.export" => {
                let profile = self
                    .profiles
                    .get(&key, &p.name)
                    .ok_or((DEVICE_ERROR, "That profile doesn't exist.".to_string()))?;
                to_value(profile)
            }
            "profiles.import" => {
                let Some(profile) = p.profile else {
                    return Err((INVALID_PARAMS, "expected a profile".into()));
                };
                if profile.format != profiles::FORMAT {
                    return Err((
                        DEVICE_ERROR,
                        "That profile was saved by a newer AnyGear. Update AnyGear, then try again."
                            .into(),
                    ));
                }
                if profile.device != key {
                    return Err((
                        DEVICE_ERROR,
                        "That profile is for a different device.".into(),
                    ));
                }
                if profile.values.is_empty() || profile.values.len() > 2000 {
                    return Err((DEVICE_ERROR, "That profile has no usable settings.".into()));
                }
                // An imported file is untrusted: every value must pass this device's definition.
                let found = self.find(p.device)?;
                self.controls.check(&found, &profile.values).map_err(|_| {
                    (
                        DEVICE_ERROR,
                        "That profile has settings this device doesn't allow, so it wasn't added."
                            .to_string(),
                    )
                })?;
                let name = self.profiles.free_name(&key, &profile.name);
                self.profiles
                    .save(
                        Profile {
                            name,
                            saved_at: profiles::now(),
                            ..profile
                        },
                        false,
                    )
                    .map_err(io_error)?;
                list()
            }
            other => Err((METHOD_NOT_FOUND, format!("unknown method: {other}"))),
        }
    }

    /// A wheel's live state. A read of the controller's input: no device lock, so it stays quick
    /// while settings are being read.
    pub fn inputs_of(&self, found: &PhysicalDevice) -> Result<Value, Failure> {
        to_value(self.controls.inputs(found).map_err(|e| (DEVICE_ERROR, e))?)
    }

    /// Lights a wheel's first `count` rev lights to test them. One output report, sent while the
    /// live view is open: no device lock, so a keyboard being read elsewhere can't make it
    /// stutter.
    pub fn lights_of(&self, found: &PhysicalDevice, count: u8) -> Result<(), Failure> {
        self.controls
            .lights(found, count)
            .map_err(|e| (DEVICE_ERROR, e))
    }

    /// Answers a device or profile request by its method name. The browser version uses this
    /// for everything; the service has its own dispatch around the same calls.
    pub fn call(&self, method: &str, p: Value) -> Result<Value, Failure> {
        const DEVICE: &str = "vendor_id and product_id";
        match method {
            "devices.list" => to_value(self.devices()?),
            "device.controls" => to_value(self.controls(params(p, DEVICE)?)?),
            "device.set" => {
                let p: SetParams = params(p, "vendor_id, product_id and value")?;
                to_value(self.set(p.device, p.value)?)
            }
            "device.inputs" => self.inputs_of(&self.find(params(p, DEVICE)?)?),
            "device.lights" => {
                let p: LightsParams = params(p, "vendor_id, product_id and count")?;
                self.lights_of(&self.find(p.device)?, p.count)?;
                Ok(Value::Null)
            }
            method if method.starts_with("profiles.") => self.profiles(method, params(p, DEVICE)?),
            other => Err((METHOD_NOT_FOUND, format!("unknown method: {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{CapabilityValue, ControlsState, DeviceControls};
    use crate::controls::MockControls;
    use crate::device::InterfaceInfo;
    use crate::discovery::MockDiscovery;

    fn mouse() -> InterfaceInfo {
        InterfaceInfo {
            vendor_id: 0x046d,
            product_id: 0xc547,
            manufacturer: Some("Logitech".into()),
            product: Some("USB Receiver".into()),
            usage_page: 0xff00,
            usage: 1,
            interface_number: 2,
            path: "mock".into(),
        }
    }

    fn controls() -> DeviceControls {
        DeviceControls {
            name: "Mouse".into(),
            definition: "mouse".into(),
            kind: "mouse".into(),
            experimental: false,
            untested: false,
            through_receiver: false,
            asleep: false,
            pending: Vec::new(),
            state: ControlsState::Ready {
                capabilities: Vec::new(),
            },
        }
    }

    fn with<T>(work: impl FnOnce(&Service) -> T) -> T {
        let discovery = MockDiscovery(vec![mouse()]);
        let mock = MockControls {
            controls: Some(controls()),
            set_result: Ok(controls()),
        };
        let dir = std::env::temp_dir().join(format!("anygear-service-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let profiles = Profiles::new(&dir);
        let lock = Mutex::new(());
        work(&Service {
            discovery: &discovery,
            controls: &mock,
            profiles: &profiles,
            device_lock: &lock,
        })
    }

    #[test]
    fn calls_by_method_name() {
        with(|s| {
            let list = s.call("devices.list", Value::Null).unwrap();
            assert_eq!(list[0]["product_id"], 0xc547);
            let device = serde_json::json!({ "vendor_id": 0x046d, "product_id": 0xc547 });
            let read = s.call("device.controls", device.clone()).unwrap();
            assert_eq!(read["name"], "Mouse");
            let mut set = device.clone();
            set["value"] = serde_json::to_value(CapabilityValue::Dpi(800)).unwrap();
            assert_eq!(s.call("device.set", set).unwrap()["name"], "Mouse");
            assert_eq!(
                s.call("profiles.list", device).unwrap()["profiles"],
                serde_json::json!([])
            );
        });
    }

    #[test]
    fn unknown_devices_methods_and_params_are_refused() {
        with(|s| {
            let missing = serde_json::json!({ "vendor_id": 1, "product_id": 2 });
            assert_eq!(
                s.call("device.controls", missing).unwrap_err().0,
                DEVICE_NOT_FOUND
            );
            assert_eq!(
                s.call("device.controls", Value::Null).unwrap_err().0,
                INVALID_PARAMS
            );
            assert_eq!(
                s.call("device.flash", Value::Null).unwrap_err().0,
                METHOD_NOT_FOUND
            );
        });
    }
}
