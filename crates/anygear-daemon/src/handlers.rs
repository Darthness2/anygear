//! Turns one line from a client into one reply.

use std::sync::{Arc, Mutex};

use anygear_core::audio::{Audio, AudioValue, MockAudio};
use anygear_core::{group_devices, CapabilityValue, Controls, Discovery, PhysicalDevice};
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
        })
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
                ctx.controls
                    .set(&found, params.value)
                    .map_err(|e| (DEVICE_ERROR, e))
            })
            .await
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
                // The live view asks many times a second; finding the device lists every HID
                // device, so remember where it is for a few seconds.
                let key = (device.vendor_id, device.product_id);
                let cached = LIVE_DEVICE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .filter(|(k, _, at)| *k == key && at.elapsed() < LIVE_DEVICE_FOR)
                    .map(|(_, d, _)| d.clone());
                let found = match cached {
                    Some(d) => d,
                    None => {
                        let d = find(ctx, device)?;
                        *LIVE_DEVICE.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((key, d.clone(), std::time::Instant::now()));
                        d
                    }
                };
                let result = ctx.controls.inputs(&found);
                if result.is_err() {
                    // Unplugged, perhaps: look for it afresh next time.
                    *LIVE_DEVICE.lock().unwrap_or_else(|e| e.into_inner()) = None;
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
