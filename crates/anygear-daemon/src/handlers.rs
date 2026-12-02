//! Turns one line from a client into one reply.

use std::sync::{Arc, Mutex};

use anygear_core::audio::{Audio, AudioValue, MockAudio};
use anygear_core::profiles::{self, Profile, ProfileList, Profiles};
use anygear_core::store::device_key;
use anygear_core::{
    group_devices, CapabilityValue, Controls, ControlsState, DeviceControls, Discovery,
    PhysicalDevice,
};
use anygear_ipc::{
    DeviceRef, Request, Response, ServiceStatus, DEVICE_ERROR, DEVICE_NOT_FOUND, INTERNAL_ERROR,
    INVALID_PARAMS, INVALID_REQUEST, METHOD_AUDIO_LIST, METHOD_AUDIO_SET, METHOD_DEVICES_LIST,
    METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_NOT_FOUND, METHOD_SERVICE_SHUTDOWN,
    METHOD_SERVICE_STATUS, PARSE_ERROR,
};
use serde::Deserialize;
use serde_json::Value;

/// What the service works with. Tests swap in mocks.
pub struct Context {
    pub discovery: Arc<dyn Discovery>,
    pub controls: Arc<dyn Controls>,
    /// Audio devices, through the OS's audio system.
    pub audio: Arc<dyn Audio>,
    /// One device conversation at a time, so two clients never interleave reports.
    pub device_lock: Mutex<()>,
    /// What `service.shutdown` does. `None` ignores it (tests).
    pub shutdown: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Saved profiles. Tests use a fresh temporary directory.
    pub profiles: Profiles,
}

/// A profile directory of its own for each test context.
fn temp_profiles() -> Profiles {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "anygear-test-profiles-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    Profiles::new(dir)
}

impl Context {
    /// For tests: no audio devices, and `service.shutdown` does nothing.
    pub fn new(discovery: Arc<dyn Discovery>, controls: Arc<dyn Controls>) -> Arc<Self> {
        Self::full(
            discovery,
            controls,
            Arc::new(MockAudio(Mutex::new(Vec::new()))),
            None,
        )
    }

    pub fn full(
        discovery: Arc<dyn Discovery>,
        controls: Arc<dyn Controls>,
        audio: Arc<dyn Audio>,
        shutdown: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            discovery,
            controls,
            audio,
            device_lock: Mutex::new(()),
            shutdown,
            profiles: temp_profiles(),
        })
    }

    /// Keeps profiles in `profiles` instead of a temporary directory.
    pub fn with_profiles(self: Arc<Self>, profiles: Profiles) -> Arc<Self> {
        let mut ctx = Arc::try_unwrap(self).unwrap_or_else(|_| panic!("context already shared"));
        ctx.profiles = profiles;
        Arc::new(ctx)
    }
}

#[derive(Deserialize)]
struct ProfileParams {
    #[serde(flatten)]
    device: DeviceRef,
    #[serde(default)]
    name: String,
    /// The new name, for `profiles.rename`.
    #[serde(default)]
    to: String,
    /// The profile to add, for `profiles.import`.
    #[serde(default)]
    profile: Option<Profile>,
}

/// What `profiles.apply` returns: the device as it is now, and its profiles.
#[derive(serde::Serialize)]
struct Applied {
    controls: DeviceControls,
    profiles: ProfileList,
}

fn io_error(e: std::io::Error) -> (i32, String) {
    if e.kind() == std::io::ErrorKind::InvalidInput {
        (DEVICE_ERROR, e.to_string())
    } else {
        (DEVICE_ERROR, format!("AnyGear couldn't save profiles: {e}"))
    }
}

/// The device's settings right now, as `CapabilityState`s.
fn current(ctx: &Context, found: &PhysicalDevice) -> Result<DeviceControls, (i32, String)> {
    match ctx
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

fn capabilities(c: &DeviceControls) -> &[anygear_core::CapabilityState] {
    match &c.state {
        ControlsState::Ready { capabilities } => capabilities,
        ControlsState::NotResponding => &[],
    }
}

/// Answers `profiles.*`.
fn profiles_request(ctx: &Context, method: &str, p: ProfileParams) -> Result<Value, (i32, String)> {
    let key = device_key(p.device.vendor_id, p.device.product_id);
    let list = |ctx: &Context| serde_json::to_value(ctx.profiles.list(&key)).unwrap_or(Value::Null);
    match method {
        "profiles.list" => Ok(list(ctx)),
        "profiles.save" => {
            let found = find(ctx, p.device)?;
            let _guard = ctx.device_lock.lock().unwrap_or_else(|e| e.into_inner());
            let now = current(ctx, &found)?;
            ctx.profiles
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
            Ok(list(ctx))
        }
        "profiles.apply" => {
            let profile = ctx
                .profiles
                .get(&key, &p.name)
                .ok_or((DEVICE_ERROR, "That profile doesn't exist.".to_string()))?;
            let found = find(ctx, p.device)?;
            let _guard = ctx.device_lock.lock().unwrap_or_else(|e| e.into_inner());
            let now = current(ctx, &found)?;
            let changes = profiles::diff(capabilities(&now), &profile.values);
            let controls = if changes.is_empty() {
                now
            } else {
                match ctx.controls.set_many(&found, changes) {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ctx.profiles.mark_changed(&key);
                        return Err((DEVICE_ERROR, e));
                    }
                }
            };
            ctx.profiles
                .set_active(&key, &profile.name)
                .map_err(io_error)?;
            serde_json::to_value(Applied {
                controls,
                profiles: ctx.profiles.list(&key),
            })
            .map_err(|e| (INTERNAL_ERROR, e.to_string()))
        }
        "profiles.rename" => {
            ctx.profiles
                .rename(&key, &p.name, &p.to)
                .map_err(io_error)?;
            Ok(list(ctx))
        }
        "profiles.delete" => {
            ctx.profiles.delete(&key, &p.name).map_err(io_error)?;
            Ok(list(ctx))
        }
        "profiles.export" => {
            let profile = ctx
                .profiles
                .get(&key, &p.name)
                .ok_or((DEVICE_ERROR, "That profile doesn't exist.".to_string()))?;
            serde_json::to_value(profile).map_err(|e| (INTERNAL_ERROR, e.to_string()))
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
            let found = find(ctx, p.device)?;
            ctx.controls.check(&found, &profile.values).map_err(|_| {
                (
                    DEVICE_ERROR,
                    "That profile has settings this device doesn't allow, so it wasn't added."
                        .to_string(),
                )
            })?;
            let name = ctx.profiles.free_name(&key, &profile.name);
            ctx.profiles
                .save(
                    Profile {
                        name,
                        saved_at: profiles::now(),
                        ..profile
                    },
                    false,
                )
                .map_err(io_error)?;
            Ok(list(ctx))
        }
        other => Err((METHOD_NOT_FOUND, format!("unknown method: {other}"))),
    }
}

#[derive(Deserialize)]
struct AudioSetParams {
    id: String,
    value: AudioValue,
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

/// Answers one request line. Never fails: every problem becomes an error reply, so one bad
/// message cannot end a connection.
pub async fn handle_line(line: &str, ctx: &Arc<Context>) -> Response {
    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(e) => return Response::err(None, PARSE_ERROR, format!("invalid JSON: {e}")),
    };
    let id = value.get("id").and_then(Value::as_u64);
    let request: Request = match serde_json::from_value(value) {
        Ok(request) => request,
        Err(e) => return Response::err(id, INVALID_REQUEST, format!("invalid request: {e}")),
    };
    let id = request.id;

    match request.method.as_str() {
        METHOD_DEVICES_LIST => {
            blocking(id, ctx, |ctx| {
                ctx.discovery
                    .enumerate()
                    .map(|interfaces| group_devices(&interfaces))
                    .map_err(|e| (INTERNAL_ERROR, e.to_string()))
            })
            .await
        }
        METHOD_SERVICE_STATUS => reply(
            id,
            &ServiceStatus {
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
        ),
        METHOD_DEVICE_CONTROLS => {
            let Ok(device) = serde_json::from_value::<DeviceRef>(request.params) else {
                return Response::err(
                    Some(id),
                    INVALID_PARAMS,
                    "expected vendor_id and product_id",
                );
            };
            blocking(id, ctx, move |ctx| {
                let found = find(ctx, device)?;
                let _guard = ctx.device_lock.lock().unwrap_or_else(|e| e.into_inner());
                ctx.controls.controls(&found).map_err(|e| (DEVICE_ERROR, e))
            })
            .await
        }
        METHOD_DEVICE_SET => {
            let Ok(params) = serde_json::from_value::<SetParams>(request.params) else {
                return Response::err(
                    Some(id),
                    INVALID_PARAMS,
                    "expected vendor_id, product_id and value",
                );
            };
            blocking(id, ctx, move |ctx| {
                let found = find(ctx, params.device)?;
                let _guard = ctx.device_lock.lock().unwrap_or_else(|e| e.into_inner());
                let result = ctx
                    .controls
                    .set(&found, params.value)
                    .map_err(|e| (DEVICE_ERROR, e));
                // Even a failed change may have changed something; never claim a match.
                let _ = ctx
                    .profiles
                    .mark_changed(&device_key(found.vendor_id, found.product_id));
                result
            })
            .await
        }
        method if method.starts_with("profiles.") => {
            let Ok(params) = serde_json::from_value::<ProfileParams>(request.params) else {
                return Response::err(
                    Some(id),
                    INVALID_PARAMS,
                    "expected vendor_id and product_id",
                );
            };
            let method = method.to_string();
            blocking(id, ctx, move |ctx| profiles_request(ctx, &method, params)).await
        }
        "device.inputs" => {
            let Ok(device) = serde_json::from_value::<DeviceRef>(request.params) else {
                return Response::err(
                    Some(id),
                    INVALID_PARAMS,
                    "expected vendor_id and product_id",
                );
            };
            // A read of the controller's input report: no device lock, so it stays quick while
            // settings are being read.
            blocking(id, ctx, move |ctx| {
                let found = find_live(ctx, device)?;
                let result = ctx.controls.inputs(&found);
                if result.is_err() {
                    forget_live();
                }
                result.map_err(|e| (DEVICE_ERROR, e))
            })
            .await
        }
        "device.lights" => {
            let Ok(params) = serde_json::from_value::<LightsParams>(request.params) else {
                return Response::err(
                    Some(id),
                    INVALID_PARAMS,
                    "expected vendor_id, product_id and count",
                );
            };
            // One output report, sent while the live view is open (it can follow the gas pedal):
            // no device lock, so a keyboard being read elsewhere can't make it stutter.
            blocking(id, ctx, move |ctx| {
                let found = find_live(ctx, params.device)?;
                let result = ctx.controls.lights(&found, params.count);
                if result.is_err() {
                    forget_live();
                }
                result.map_err(|e| (DEVICE_ERROR, e))
            })
            .await
        }
        METHOD_AUDIO_LIST => {
            blocking(id, ctx, |ctx| {
                ctx.audio.list().map_err(|e| (DEVICE_ERROR, e))
            })
            .await
        }
        "audio.levels" => {
            blocking(id, ctx, |ctx| {
                ctx.audio.levels().map_err(|e| (DEVICE_ERROR, e))
            })
            .await
        }
        "audio.formats" => {
            let Some(device) = request
                .params
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                return Response::err(Some(id), INVALID_PARAMS, "expected id");
            };
            blocking(id, ctx, move |ctx| {
                ctx.audio.formats(&device).map_err(|e| (DEVICE_ERROR, e))
            })
            .await
        }
        METHOD_AUDIO_SET => {
            let Ok(params) = serde_json::from_value::<AudioSetParams>(request.params) else {
                return Response::err(Some(id), INVALID_PARAMS, "expected id and value");
            };
            blocking(id, ctx, move |ctx| {
                ctx.audio
                    .set(&params.id, params.value)
                    .and_then(|()| ctx.audio.list())
                    .map_err(|e| (DEVICE_ERROR, e))
            })
            .await
        }
        METHOD_SERVICE_SHUTDOWN => {
            // Reply first, then exit shortly after so the reply reaches the client. Clients start
            // the service again on their next request.
            if let Some(shutdown) = &ctx.shutdown {
                let shutdown = Arc::clone(shutdown);
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                    shutdown();
                });
            }
            Response::ok(id, Value::Bool(true))
        }
        other => Response::err(
            Some(id),
            METHOD_NOT_FOUND,
            format!("unknown method: {other}"),
        ),
    }
}

/// The device the live view last read, and when it was found.
type LiveDevice = Option<((u16, u16), PhysicalDevice, std::time::Instant)>;
static LIVE_DEVICE: std::sync::Mutex<LiveDevice> = std::sync::Mutex::new(None);
const LIVE_DEVICE_FOR: std::time::Duration = std::time::Duration::from_secs(3);

/// Finds a device the live view uses. It asks many times a second and finding a device lists
/// every HID device, so where it is is remembered for a few seconds.
fn find_live(ctx: &Context, device: DeviceRef) -> Result<PhysicalDevice, (i32, String)> {
    let key = (device.vendor_id, device.product_id);
    let cached = LIVE_DEVICE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(k, _, at)| *k == key && at.elapsed() < LIVE_DEVICE_FOR)
        .map(|(_, d, _)| d.clone());
    if let Some(d) = cached {
        return Ok(d);
    }
    let d = find(ctx, device)?;
    *LIVE_DEVICE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((key, d.clone(), std::time::Instant::now()));
    Ok(d)
}

/// After a failure (unplugged, perhaps): look for the device afresh next time.
fn forget_live() {
    *LIVE_DEVICE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn find(ctx: &Context, device: DeviceRef) -> Result<PhysicalDevice, (i32, String)> {
    let interfaces = ctx
        .discovery
        .enumerate()
        .map_err(|e| (INTERNAL_ERROR, e.to_string()))?;
    group_devices(&interfaces)
        .into_iter()
        .find(|d| d.vendor_id == device.vendor_id && d.product_id == device.product_id)
        .ok_or_else(|| {
            (
                DEVICE_NOT_FOUND,
                "That device isn't connected any more.".to_string(),
            )
        })
}

/// Runs device work off the async threads, since HID calls block.
async fn blocking<T, F>(id: u64, ctx: &Arc<Context>, work: F) -> Response
where
    T: serde::Serialize + Send + 'static,
    F: FnOnce(&Context) -> Result<T, (i32, String)> + Send + 'static,
{
    let ctx = Arc::clone(ctx);
    match tokio::task::spawn_blocking(move || work(&ctx)).await {
        Ok(Ok(result)) => reply(id, &result),
        Ok(Err((code, message))) => Response::err(Some(id), code, message),
        Err(e) => Response::err(Some(id), INTERNAL_ERROR, format!("request failed: {e}")),
    }
}

fn reply<T: serde::Serialize>(id: u64, result: &T) -> Response {
    match serde_json::to_value(result) {
        Ok(value) => Response::ok(id, value),
        Err(e) => Response::err(Some(id), INTERNAL_ERROR, e.to_string()),
    }
}
