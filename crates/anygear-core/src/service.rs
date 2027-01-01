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
use crate::report::{self, CheckResult};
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

/// `device.report_check`: one change of a guided report, or putting it back.
#[derive(Deserialize)]
pub struct ReportCheckParams {
    #[serde(flatten)]
    pub device: DeviceRef,
    pub value: CapabilityValue,
}

/// `device.report`: the results of a guided report, to be put together.
#[derive(Deserialize)]
pub struct ReportParams {
    #[serde(flatten)]
    pub device: DeviceRef,
    pub checks: Vec<CheckResult>,
    #[serde(default)]
    pub notes: Option<String>,
    /// "desktop" (the default) or "web".
    #[serde(default)]
    pub platform: Option<String>,
    /// "Windows", "macOS", "Linux" or "ChromeOS"; the service knows its own.
    #[serde(default)]
    pub os: Option<String>,
    /// "Edge 137", on the website.
    #[serde(default)]
    pub browser: Option<String>,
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
    /// The app, for `profiles.link_app` and `profiles.unlink_app`.
    #[serde(default)]
    pub app: String,
}

/// A profile the service switched to because an app came to the front.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Switched {
    pub device: String,
    pub profile: String,
    /// Why it couldn't be applied, in words for people.
    pub error: Option<String>,
}

#[derive(Deserialize)]
struct SetParams {
    #[serde(flatten)]
    device: DeviceRef,
    value: CapabilityValue,
}

#[derive(Deserialize)]
pub struct FfbStepParams {
    #[serde(flatten)]
    pub device: DeviceRef,
    /// The force to push with, from -1 to 1; the sign is the direction.
    pub level: f32,
}

#[derive(Deserialize)]
struct LutParams {
    steps: Vec<crate::ffb::Step>,
}

#[derive(Deserialize)]
struct LightsParams {
    #[serde(flatten)]
    device: DeviceRef,
    count: u8,
}

/// `device.wheel_action`: something a wheel base does once.
#[derive(Deserialize)]
pub struct WheelActionParams {
    #[serde(flatten)]
    pub device: DeviceRef,
    pub action: crate::moza::Action,
}

/// `device.screen`: a picture for a keyboard's screen, one bit per dot.
#[derive(Deserialize)]
pub struct ScreenParams {
    #[serde(flatten)]
    pub device: DeviceRef,
    pub picture: Vec<u8>,
}

/// One part of measuring a wheel's force feedback.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FfbAction {
    Begin,
    Step(f32),
    End,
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

    /// Applies a saved profile to a connected device: only what differs is changed. `by_app` when
    /// an app coming to the front asked for it, not a person: then a change that restarts the
    /// device is left out, because it would drop off USB for seconds at every switch.
    fn apply(&self, found: &PhysicalDevice, name: &str, by_app: bool) -> Result<Applied, Failure> {
        let key = device_key(found.vendor_id, found.product_id);
        let profile = self
            .profiles
            .get(&key, name)
            .ok_or((DEVICE_ERROR, "That profile doesn't exist.".to_string()))?;
        let _guard = self.lock();
        let now = self.current(found)?;
        let mut changes = profiles::diff(capabilities(&now), &profile.values);
        if by_app {
            changes.retain(|v| !self.controls.restarts(found, v));
        }
        let controls = if changes.is_empty() {
            now
        } else {
            match self.controls.set_many(found, changes) {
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
        Ok(Applied {
            controls,
            profiles: self.profiles.list(&key),
        })
    }

    /// `app` came to the front: switches every connected device that has a profile for it (or
    /// a fallback) and isn't on that profile already. Devices with unsaved changes to the
    /// profile they're on are left alone, so switching apps never throws away someone's edits.
    pub fn switch_for_app(&self, app: &str) -> Vec<Switched> {
        let devices = self.profiles.switching_devices();
        if devices.is_empty() {
            return Vec::new();
        }
        let Ok(connected) = self.devices() else {
            return Vec::new();
        };
        let mut switched = Vec::new();
        for key in devices {
            let Some(found) = connected
                .iter()
                .find(|d| device_key(d.vendor_id, d.product_id) == key)
            else {
                continue;
            };
            let list = self.profiles.list(&key);
            let Some(target) = profiles::pick(&list.apps, list.fallback.as_deref(), app) else {
                continue;
            };
            if list.active.as_deref() == Some(target) || list.changed {
                continue;
            }
            let error = self
                .apply(found, target, true)
                .err()
                .map(|(_, message)| message);
            switched.push(Switched {
                device: key,
                profile: target.to_string(),
                error,
            });
        }
        switched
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
                let found = self.find(p.device)?;
                to_value(self.apply(&found, &p.name, false)?)
            }
            "profiles.link_app" => {
                self.profiles
                    .link_app(&key, &p.app, &p.name)
                    .map_err(io_error)?;
                list()
            }
            "profiles.unlink_app" => {
                self.profiles.unlink_app(&key, &p.app).map_err(io_error)?;
                list()
            }
            "profiles.set_fallback" => {
                self.profiles
                    .set_fallback(&key, Some(&p.name))
                    .map_err(io_error)?;
                list()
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

    /// Centres or restarts a wheel base. Takes the device lock: its settings port is one at a time.
    pub fn wheel_action(&self, p: WheelActionParams) -> Result<(), Failure> {
        let found = self.find(p.device)?;
        let _guard = self.lock();
        self.controls
            .wheel_action(&found, p.action)
            .map_err(|e| (DEVICE_ERROR, e))
    }

    /// Shows a picture on a keyboard's screen.
    pub fn screen(&self, p: ScreenParams) -> Result<(), Failure> {
        let found = self.find(p.device)?;
        let _guard = self.lock();
        self.controls
            .screen(&found, &p.picture)
            .map_err(|e| (DEVICE_ERROR, e))
    }

    /// Force feedback measuring, for a LUT: `begin`, `step` and `end` (see `ffb`). No device
    /// lock: a step takes most of a second and only the wheel itself is involved.
    pub fn ffb_of(&self, found: &PhysicalDevice, action: FfbAction) -> Result<Value, Failure> {
        let fail = |e| (DEVICE_ERROR, e);
        match action {
            FfbAction::Begin => self.controls.ffb_begin(found).map_err(fail)?,
            FfbAction::Step(level) => {
                return to_value(self.controls.ffb_step(found, level).map_err(fail)?)
            }
            FfbAction::End => {
                let reconnected = self.controls.ffb_end(found).map_err(fail)?;
                return Ok(serde_json::json!({ "reconnected": reconnected }));
            }
        }
        Ok(Value::Null)
    }

    /// The device's settings and its definition, for a report.
    fn report_subject(
        &self,
        device: DeviceRef,
    ) -> Result<
        (
            PhysicalDevice,
            DeviceControls,
            crate::definitions::Definition,
        ),
        Failure,
    > {
        let found = self.find(device)?;
        let controls = {
            let _guard = self.lock();
            self.current(&found)?
        };
        let def = crate::definitions::by_id(&controls.definition).ok_or((
            DEVICE_ERROR,
            "AnyGear can't change settings on this device yet.".to_string(),
        ))?;
        Ok((found, controls, def))
    }

    /// `device.report_plan`: the safe checks a guided report would run on this device now.
    pub fn report_plan(&self, device: DeviceRef) -> Result<Value, Failure> {
        let (found, controls, def) = self.report_subject(device)?;
        let mut checks = report::plan(&def, capabilities(&controls));
        for check in checks.iter_mut().filter(|c| c.capability == "live_input") {
            check.plausible = Some(self.inputs_of(&found).is_ok());
        }
        to_value(serde_json::json!({
            "name": controls.name,
            "definition": def.id,
            "checks": checks,
        }))
    }

    /// `device.report_check`: makes one change of a guided report (or puts it back) through the
    /// usual `set`, and says whether the device reads back as asked.
    pub fn report_check(&self, p: ReportCheckParams) -> Result<Value, Failure> {
        let controls = self.set(p.device, p.value.clone())?;
        to_value(serde_json::json!({
            "matched": report::read_back(&p.value, capabilities(&controls)),
            "controls": controls,
        }))
    }

    /// `device.report`: puts a guided report's results together as the evidence library's JSON.
    pub fn report(&self, p: ReportParams) -> Result<Value, Failure> {
        let (found, controls, def) = self.report_subject(p.device)?;
        let platform = p.platform.unwrap_or_else(|| "desktop".into());
        if platform != "desktop" && platform != "web" {
            return Err((INVALID_PARAMS, "platform is desktop or web".into()));
        }
        let os = match p.os.as_deref() {
            Some(os @ ("Windows" | "macOS" | "Linux" | "ChromeOS")) => os.to_string(),
            Some(_) => {
                return Err((
                    INVALID_PARAMS,
                    "os is Windows, macOS, Linux or ChromeOS".into(),
                ))
            }
            None => report::this_os()
                .ok_or((INVALID_PARAMS, "expected os".to_string()))?
                .to_string(),
        };
        let browser = p.browser.filter(|b| {
            b.len() <= 30
                && b.split_once(' ').is_some_and(|(name, n)| {
                    name.chars().all(|c| c.is_ascii_alphabetic())
                        && !n.is_empty()
                        && n.chars().all(|c| c.is_ascii_digit())
                })
        });
        let wireless_id = controls
            .through_receiver
            .then(|| {
                def.matches
                    .iter()
                    .find(|m| m.vendor_id == found.vendor_id)
                    .and_then(|m| m.wireless_id)
            })
            .flatten();
        let facts = report::DeviceFacts {
            definition_id: def.id.clone(),
            vendor_id: found.vendor_id,
            product_id: found.product_id,
            wireless_id,
            name: found.product.clone(),
            interfaces: found
                .interfaces
                .iter()
                .map(|i| (i.usage_page, i.usage))
                .collect(),
        };
        let env = report::Environment {
            version: env!("CARGO_PKG_VERSION").to_string(),
            platform,
            os,
            browser,
        };
        report::assemble(
            &def,
            &facts,
            &env,
            &p.checks,
            p.notes.as_deref(),
            crate::clock::unix_secs(),
        )
        .map_err(|e| (INVALID_PARAMS, e))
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
            "device.wheel_action" => {
                self.wheel_action(params(p, "vendor_id, product_id and action")?)?;
                Ok(Value::Null)
            }
            "device.screen" => {
                self.screen(params(p, "vendor_id, product_id and picture")?)?;
                Ok(Value::Null)
            }
            "device.ffb_begin" => self.ffb_of(&self.find(params(p, DEVICE)?)?, FfbAction::Begin),
            "device.ffb_step" => {
                let p: FfbStepParams = params(p, "vendor_id, product_id and level")?;
                self.ffb_of(&self.find(p.device)?, FfbAction::Step(p.level))
            }
            "device.ffb_end" => self.ffb_of(&self.find(params(p, DEVICE)?)?, FfbAction::End),
            "ffb.lut" => {
                let p: LutParams = params(p, "steps")?;
                to_value(crate::ffb::lut(&p.steps).map_err(|e| (INVALID_PARAMS, e))?)
            }
            "device.report_plan" => self.report_plan(params(p, DEVICE)?),
            "device.report_check" => {
                self.report_check(params(p, "vendor_id, product_id and value")?)
            }
            "device.report" => self.report(params(p, "vendor_id, product_id and checks")?),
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
            evidence: None,
            notice: None,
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

    /// A keyboard that restarts to change its polling rate, noting what it is told to change.
    struct Restarting {
        now: DeviceControls,
        made: Mutex<Vec<CapabilityValue>>,
    }

    impl Controls for Restarting {
        fn controls(&self, _: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
            Ok(Some(self.now.clone()))
        }
        fn set(&self, _: &PhysicalDevice, v: CapabilityValue) -> Result<DeviceControls, String> {
            self.made.lock().unwrap().push(v);
            Ok(self.now.clone())
        }
        fn restarts(&self, _: &PhysicalDevice, v: &CapabilityValue) -> bool {
            matches!(v, CapabilityValue::PollingRate(_))
        }
    }

    #[test]
    fn switching_by_app_never_restarts_the_device_but_applying_by_hand_may() {
        let mut now = controls();
        now.state = ControlsState::Ready {
            capabilities: vec![
                CapabilityState::DeadZone {
                    top: 0,
                    bottom: 0,
                    max: 1000,
                },
                CapabilityState::PollingRate {
                    hz: Some(8000),
                    choices: vec![1000, 8000],
                    changeable: true,
                },
            ],
        };
        let keyboard = Restarting {
            now,
            made: Mutex::new(Vec::new()),
        };
        let discovery = MockDiscovery(vec![mouse()]);
        let dir = std::env::temp_dir().join(format!("anygear-by-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let profiles = Profiles::new(&dir);
        let key = device_key(0x046d, 0xc547);
        let dead_zone = CapabilityValue::DeadZone {
            top: 200,
            bottom: 200,
        };
        let rate = CapabilityValue::PollingRate(1000);
        profiles
            .save(
                Profile {
                    format: profiles::FORMAT,
                    name: "Typing".into(),
                    device: key.clone(),
                    saved_at: 0,
                    values: vec![dead_zone.clone(), rate.clone()],
                },
                false,
            )
            .unwrap();
        profiles.link_app(&key, "chrome.exe", "Typing").unwrap();
        let lock = Mutex::new(());
        let s = Service {
            discovery: &discovery,
            controls: &keyboard,
            profiles: &profiles,
            device_lock: &lock,
        };

        let switched = s.switch_for_app("chrome.exe");
        assert_eq!(switched.len(), 1);
        assert_eq!(switched[0].error, None);
        assert_eq!(
            *keyboard.made.lock().unwrap(),
            std::slice::from_ref(&dead_zone)
        );
        assert_eq!(profiles.list(&key).active.as_deref(), Some("Typing"));

        keyboard.made.lock().unwrap().clear();
        s.call(
            "profiles.apply",
            serde_json::json!({ "vendor_id": 0x046d, "product_id": 0xc547, "name": "Typing" }),
        )
        .unwrap();
        assert_eq!(*keyboard.made.lock().unwrap(), [dead_zone, rate]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn force_feedback_is_refused_without_it_and_the_lut_is_made_from_a_run() {
        with(|s| {
            let device = serde_json::json!({ "vendor_id": 0x046d, "product_id": 0xc547 });
            for method in ["device.ffb_begin", "device.ffb_end"] {
                assert_eq!(s.call(method, device.clone()).unwrap_err().0, DEVICE_ERROR);
            }
            let mut step = device.clone();
            step["level"] = 0.5.into();
            assert_eq!(s.call("device.ffb_step", step).unwrap_err().0, DEVICE_ERROR);
            assert_eq!(
                s.call("device.ffb_step", device).unwrap_err().0,
                INVALID_PARAMS,
                "no level"
            );
            let steps: Vec<Value> = (1..=10)
                .map(|i| serde_json::json!({ "level": i as f32 / 10.0, "moved": i as f32 * 5.0 }))
                .collect();
            let lut = s
                .call("ffb.lut", serde_json::json!({ "steps": steps }))
                .unwrap();
            assert_eq!(lut["points"].as_array().unwrap().len(), 101);
            assert!(lut["text"].as_str().unwrap().starts_with("0.000|0.000\n"));
            assert_eq!(
                s.call("ffb.lut", serde_json::json!({ "steps": [] }))
                    .unwrap_err()
                    .0,
                INVALID_PARAMS
            );
        });
    }

    #[test]
    fn a_picture_is_refused_by_a_device_without_a_screen() {
        with(|s| {
            let mut p = serde_json::json!({ "vendor_id": 0x046d, "product_id": 0xc547 });
            assert_eq!(
                s.call("device.screen", p.clone()).unwrap_err().0,
                INVALID_PARAMS,
                "no picture"
            );
            p["picture"] = vec![0u8; 640].into();
            assert_eq!(s.call("device.screen", p).unwrap_err().0, DEVICE_ERROR);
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

    #[test]
    fn a_guided_report_plans_checks_and_puts_together_json_without_paths() {
        use crate::capability::CapabilityState;
        let mut device = mouse();
        device.path = r"\?\HID#VID_046D&PID_C547&MI_02#7&2b1c3d4e&0&0000#{4d1e55b2}".into();
        let discovery = MockDiscovery(vec![device]);
        let mut mouse_controls = controls();
        mouse_controls.definition = "logitech-g-pro-x-superlight".into();
        mouse_controls.through_receiver = true;
        mouse_controls.state = ControlsState::Ready {
            capabilities: vec![
                CapabilityState::Battery {
                    percent: Some(70),
                    charging: false,
                },
                CapabilityState::Dpi {
                    value: 800,
                    choices: vec![400, 800, 1600],
                    changeable: true,
                },
            ],
        };
        let mut after = mouse_controls.clone();
        after.state = ControlsState::Ready {
            capabilities: vec![CapabilityState::Dpi {
                value: 400,
                choices: vec![400, 800, 1600],
                changeable: true,
            }],
        };
        let mock = MockControls {
            controls: Some(mouse_controls),
            set_result: Ok(after),
        };
        let dir = std::env::temp_dir().join(format!("anygear-report-{}", std::process::id()));
        let profiles = Profiles::new(&dir);
        let lock = Mutex::new(());
        let s = Service {
            discovery: &discovery,
            controls: &mock,
            profiles: &profiles,
            device_lock: &lock,
        };
        let device = serde_json::json!({ "vendor_id": 0x046d, "product_id": 0xc547 });
        let plan = s.call("device.report_plan", device.clone()).unwrap();
        let checks = plan["checks"].as_array().unwrap();
        let dpi = checks
            .iter()
            .find(|c| c["capability"] == "dpi" && c["kind"] == "write")
            .unwrap();
        assert_eq!(
            dpi["change"],
            serde_json::json!({ "kind": "dpi", "value": 400 })
        );
        let mut step = device.clone();
        step["value"] = dpi["change"].clone();
        assert_eq!(
            s.call("device.report_check", step).unwrap()["matched"],
            true
        );
        let mut params = device.clone();
        params["checks"] = serde_json::json!([
            { "capability": "battery", "kind": "read", "plausible": true },
            { "capability": "dpi", "kind": "write", "requested": 400, "original": 800,
              "readback_matched": true, "observed": "yes", "restored": true }
        ]);
        params["os"] = "Linux".into();
        let report = s.call("device.report", params.clone()).unwrap();
        assert_eq!(report["device"]["connection"], "receiver");
        assert_eq!(report["device"]["wireless_id"], "4093");
        assert_eq!(report["anygear"]["os"], "Linux");
        assert_eq!(report["result"], "all_worked");
        let text = report.to_string();
        assert!(
            !text.contains("HID#") && !text.contains("2b1c3d4e"),
            "{text}"
        );
        // A capability the definition lacks, or a made-up system, is refused.
        params["checks"][0]["capability"] = "wheel_range".into();
        assert_eq!(
            s.call("device.report", params.clone()).unwrap_err().0,
            INVALID_PARAMS
        );
        params["checks"][0]["capability"] = "battery".into();
        params["os"] = "Windows 11 at home".into();
        assert_eq!(
            s.call("device.report", params).unwrap_err().0,
            INVALID_PARAMS
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
