//! Turns one line from a client into one reply.

use std::sync::{Arc, Mutex};

use anygear_core::audio::equalizer::Setting;
use anygear_core::audio::{Audio, AudioValue, MockAudio};
use anygear_core::profiles::Profiles;
use anygear_core::service::{DeviceRef, Failure, ProfileParams, Service, Switched};
use anygear_core::{CapabilityValue, Controls, Discovery, PhysicalDevice};
use anygear_ipc::{
    Request, Response, ServiceStatus, DEVICE_ERROR, INTERNAL_ERROR, INVALID_PARAMS,
    INVALID_REQUEST, METHOD_AUDIO_LIST, METHOD_AUDIO_SET, METHOD_DEVICES_LIST,
    METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_NOT_FOUND, METHOD_SERVICE_SHUTDOWN,
    METHOD_SERVICE_STATUS, PARSE_ERROR,
};
use serde::Deserialize;
use serde_json::Value;

use crate::apps::AppState;
use crate::input::{self, Bound};
use anygear_core::macros::{self, Macro, Macros};
use std::sync::atomic::AtomicBool;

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
    /// The app in front and the apps seen lately, for per-app profiles.
    pub apps: Mutex<AppState>,
    /// Saved macros.
    pub macros: Macros,
    /// The trigger keys macros use now, for the key watcher.
    pub bound: Bound,
    /// Why macros can't be triggered here, when they can't.
    pub macro_problem: Mutex<Option<String>>,
    /// Whether the service watches for trigger keys at all. Tests don't.
    pub(crate) key_watch_wanted: AtomicBool,
    /// Whether the key watcher has been started.
    pub(crate) key_watch_started: AtomicBool,
    /// The macro playing now: its trigger and the switch that stops it.
    playing: Mutex<Option<(u8, Arc<AtomicBool>)>>,
}

/// Macro requests' params.
#[derive(Deserialize, Default)]
struct MacroParams {
    #[serde(default)]
    name: String,
    #[serde(default, rename = "macro")]
    the_macro: Option<Macro>,
    /// The name of the macro being edited, when it is renamed.
    #[serde(default)]
    replaces: Option<String>,
}

/// What `macros.list` returns.
#[derive(serde::Serialize)]
struct MacroList {
    macros: Vec<Macro>,
    /// Why macros can't be triggered here; `None` when they can.
    problem: Option<String>,
}

/// A directory of its own for each test context.
fn temp_profiles_dir() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "anygear-test-profiles-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn temp_profiles() -> Profiles {
    Profiles::new(temp_profiles_dir())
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
            apps: Mutex::new(AppState::default()),
            macros: Macros::new(temp_profiles_dir().join("macros.json")),
            bound: Bound::default(),
            macro_problem: Mutex::new(None),
            key_watch_wanted: AtomicBool::new(false),
            key_watch_started: AtomicBool::new(false),
            playing: Mutex::new(None),
        })
    }

    /// Keeps profiles in `profiles` instead of a temporary directory.
    pub fn with_profiles(self: Arc<Self>, profiles: Profiles) -> Arc<Self> {
        let mut ctx = Arc::try_unwrap(self).unwrap_or_else(|_| panic!("context already shared"));
        ctx.profiles = profiles;
        Arc::new(ctx)
    }

    /// Keeps macros in `macros` instead of a temporary file.
    pub fn with_macros(self: Arc<Self>, macros: Macros) -> Arc<Self> {
        let mut ctx = Arc::try_unwrap(self).unwrap_or_else(|_| panic!("context already shared"));
        ctx.macros = macros;
        ctx.bound
            .store(ctx.macros.triggers(), std::sync::atomic::Ordering::Relaxed);
        Arc::new(ctx)
    }

    /// A trigger key arrived: plays its macro on a thread of its own. The same key again while
    /// it plays stops it; other keys wait until it's done.
    pub fn trigger(self: &Arc<Self>, key: u8) {
        let mut playing = self.playing.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((current, stop)) = playing.as_ref() {
            if *current == key {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            return;
        }
        let Some(m) = self.macros.for_trigger(key) else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        *playing = Some((key, Arc::clone(&stop)));
        let ctx = Arc::clone(self);
        std::thread::spawn(move || {
            let result = input::injector().and_then(|mut out| {
                macros::play(&m, out.as_mut(), &stop, &|d| std::thread::sleep(d))
            });
            if let Err(e) = result {
                crate::log::line(&format!("macro {} stopped: {e}", m.name));
            }
            *ctx.playing.lock().unwrap_or_else(|e| e.into_inner()) = None;
        });
    }

    /// Answers `macros.*`.
    fn macros_call(self: &Arc<Self>, method: &str, p: MacroParams) -> Result<Value, Failure> {
        let saved = |r: std::io::Result<Vec<Macro>>| {
            let list = r.map_err(|e| {
                if e.kind() == std::io::ErrorKind::InvalidInput {
                    (DEVICE_ERROR, e.to_string())
                } else {
                    (DEVICE_ERROR, format!("AnyGear couldn't save macros: {e}"))
                }
            })?;
            self.bound
                .store(self.macros.triggers(), std::sync::atomic::Ordering::Relaxed);
            crate::start_key_watch(self);
            Ok(list)
        };
        let macros = match method {
            "macros.list" => self.macros.list(),
            "macros.save" => {
                let m = p
                    .the_macro
                    .ok_or((INVALID_PARAMS, "expected a macro".to_string()))?;
                saved(self.macros.save(m, p.replaces.as_deref()))?
            }
            "macros.delete" => saved(self.macros.delete(&p.name))?,
            "macros.stop" => {
                if let Some((_, stop)) = self
                    .playing
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                {
                    stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                self.macros.list()
            }
            _ => {
                return Err((METHOD_NOT_FOUND, format!("unknown method: {method}")));
            }
        };
        let problem = self
            .macro_problem
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        serde_json::to_value(MacroList { macros, problem })
            .map_err(|e| (INTERNAL_ERROR, e.to_string()))
    }
}

impl Context {
    /// `app` came to the front: remembers it and, if it's a different app, switches devices that
    /// have a profile for it. Returns what was switched.
    pub fn app_in_front(&self, app: &str) -> Vec<Switched> {
        let changed = self.apps().front(app);
        if !changed {
            return Vec::new();
        }
        let current = self.apps().current.clone().unwrap_or_default();
        let switched = self.service().switch_for_app(&current);
        if !switched.is_empty() {
            self.apps().switched.clone_from(&switched);
        }
        switched
    }

    /// Notes whether the app in front can be seen, and why not.
    pub fn watching(&self, result: Result<(), String>) {
        let mut apps = self.apps();
        apps.watching = result.is_ok();
        apps.reason = result.err();
    }

    fn apps(&self) -> std::sync::MutexGuard<'_, AppState> {
        self.apps.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The shared request logic, over this context's devices and profiles.
    fn service(&self) -> Service<'_> {
        Service {
            discovery: self.discovery.as_ref(),
            controls: self.controls.as_ref(),
            profiles: &self.profiles,
            device_lock: &self.device_lock,
        }
    }
}

#[derive(Deserialize)]
struct AudioSetParams {
    id: String,
    value: AudioValue,
}

#[derive(Deserialize)]
struct EqualizerParams {
    id: String,
    setting: Option<Setting>,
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
        METHOD_DEVICES_LIST => blocking(id, ctx, |ctx| ctx.service().devices()).await,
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
            blocking(id, ctx, move |ctx| ctx.service().controls(device)).await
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
                ctx.service().set(params.device, params.value)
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
            blocking(id, ctx, move |ctx| ctx.service().profiles(&method, params)).await
        }
        // Measuring a wheel's force feedback for a LUT, and turning the run into the file.
        method @ ("device.ffb_begin" | "device.ffb_step" | "device.ffb_end" | "ffb.lut") => {
            let method = method.to_string();
            let params = request.params;
            blocking(id, ctx, move |ctx| ctx.service().call(&method, params)).await
        }
        // Things a device does once: a picture on its screen, a wheel base centring or restarting.
        method @ ("device.screen" | "device.wheel_action") => {
            let method = method.to_string();
            let params = request.params;
            blocking(id, ctx, move |ctx| ctx.service().call(&method, params)).await
        }
        // A guided report for the evidence library: its changes go through the usual set.
        method @ ("device.report_plan" | "device.report_check" | "device.report") => {
            let method = method.to_string();
            let params = request.params;
            blocking(id, ctx, move |ctx| ctx.service().call(&method, params)).await
        }
        "device.inputs" => {
            let Ok(device) = serde_json::from_value::<DeviceRef>(request.params) else {
                return Response::err(
                    Some(id),
                    INVALID_PARAMS,
                    "expected vendor_id and product_id",
                );
            };
            blocking(id, ctx, move |ctx| {
                let found = find_live(ctx, device)?;
                let result = ctx.service().inputs_of(&found);
                if result.is_err() {
                    forget_live();
                }
                result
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
            blocking(id, ctx, move |ctx| {
                let found = find_live(ctx, params.device)?;
                let result = ctx.service().lights_of(&found, params.count);
                if result.is_err() {
                    forget_live();
                }
                result
            })
            .await
        }
        "apps.recent" => reply(id, &*ctx.apps()),
        // Other makers' apps (G HUB, Synapse) that fight AnyGear over devices.
        "rivals.list" => {
            blocking(id, ctx, |_| {
                Ok(serde_json::json!({ "running": crate::rivals::running() }))
            })
            .await
        }
        "rivals.close" => {
            let Some(name) = request.params.get("name").and_then(Value::as_str) else {
                return Response::err(Some(id), INVALID_PARAMS, "expected name");
            };
            let name = name.to_string();
            blocking(id, ctx, move |_| {
                let left = crate::rivals::close(&name).map_err(|e| (INVALID_PARAMS, e))?;
                Ok(serde_json::json!({ "left": left, "running": crate::rivals::running() }))
            })
            .await
        }
        method if method.starts_with("macros.") => {
            let params = if request.params.is_null() {
                MacroParams::default()
            } else {
                match serde_json::from_value::<MacroParams>(request.params) {
                    Ok(p) => p,
                    Err(e) => {
                        return Response::err(Some(id), INVALID_PARAMS, format!("bad macro: {e}"))
                    }
                }
            };
            match ctx.macros_call(method, params) {
                Ok(v) => Response::ok(id, v),
                Err((code, message)) => Response::err(Some(id), code, message),
            }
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
        // The equaliser the computer runs for an output: read with an id, set with `setting` too.
        "audio.equalizer" => {
            let Ok(params) = serde_json::from_value::<EqualizerParams>(request.params) else {
                return Response::err(
                    Some(id),
                    INVALID_PARAMS,
                    "expected id, and setting to change it",
                );
            };
            blocking(id, ctx, move |ctx| {
                match &params.setting {
                    Some(setting) => ctx.audio.set_equalizer(&params.id, setting),
                    None => ctx.audio.equalizer(&params.id),
                }
                .map_err(|e| (DEVICE_ERROR, e))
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
fn find_live(ctx: &Context, device: DeviceRef) -> Result<PhysicalDevice, Failure> {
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
    let d = ctx.service().find(device)?;
    *LIVE_DEVICE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((key, d.clone(), std::time::Instant::now()));
    Ok(d)
}

/// After a failure (unplugged, perhaps): look for the device afresh next time.
fn forget_live() {
    *LIVE_DEVICE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Runs device work off the async threads, since HID calls block.
async fn blocking<T, F>(id: u64, ctx: &Arc<Context>, work: F) -> Response
where
    T: serde::Serialize + Send + 'static,
    F: FnOnce(&Context) -> Result<T, Failure> + Send + 'static,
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

#[cfg(test)]
mod tests {
    use anygear_core::service;

    #[test]
    fn shared_errors_use_the_protocol_codes() {
        assert_eq!(service::DEVICE_ERROR, anygear_ipc::DEVICE_ERROR);
        assert_eq!(service::DEVICE_NOT_FOUND, anygear_ipc::DEVICE_NOT_FOUND);
        assert_eq!(service::INTERNAL_ERROR, anygear_ipc::INTERNAL_ERROR);
        assert_eq!(service::INVALID_PARAMS, anygear_ipc::INVALID_PARAMS);
        assert_eq!(service::METHOD_NOT_FOUND, anygear_ipc::METHOD_NOT_FOUND);
    }
}
