//! The AnyGear desktop app. It never opens a device: every command goes through the service.

mod tray;

use anygear_core::audio::{AudioDevice, AudioFormat, AudioLevel, AudioValue};
use anygear_core::{CapabilityValue, DeviceControls, PhysicalDevice};
use anygear_ipc::{
    connect_or_start, find_daemon, Client, ClientError, Endpoint, ServiceStatus,
    METHOD_DEVICES_LIST, METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_SERVICE_SHUTDOWN,
    METHOD_SERVICE_STATUS,
};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

/// Device errors from the service are already written for people; pass them through as-is.
fn message(e: ClientError) -> String {
    match e {
        ClientError::Rpc { message, .. } => message,
        other => other.to_string(),
    }
}

/// Set once an update starts. From then on the app must not start the service again: the
/// installer needs to replace its program file, and the app's regular refreshes would otherwise
/// restart it within a couple of seconds (the cause of "Error opening file for writing").
static UPDATING: AtomicBool = AtomicBool::new(false);

/// Connects to the current user's service, starting it if it isn't running.
pub(crate) async fn client() -> Result<Client, String> {
    if UPDATING.load(Ordering::SeqCst) {
        return Err("AnyGear is updating.".into());
    }
    let endpoint = Endpoint::default_for_user()
        .map_err(|e| format!("Could not work out where the AnyGear service listens: {e}"))?;
    connect_or_start(&endpoint, find_daemon())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_devices() -> Result<Vec<PhysicalDevice>, String> {
    client()
        .await?
        .call(METHOD_DEVICES_LIST, Value::Null)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn service_status() -> Result<ServiceStatus, String> {
    client()
        .await?
        .call(METHOD_SERVICE_STATUS, Value::Null)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn device_controls(
    vendor_id: u16,
    product_id: u16,
) -> Result<Option<DeviceControls>, String> {
    client()
        .await?
        .call(
            METHOD_DEVICE_CONTROLS,
            json!({ "vendor_id": vendor_id, "product_id": product_id }),
        )
        .await
        .map_err(message)
}

#[tauri::command]
async fn device_set(
    vendor_id: u16,
    product_id: u16,
    value: CapabilityValue,
) -> Result<DeviceControls, String> {
    client()
        .await?
        .call(
            METHOD_DEVICE_SET,
            json!({ "vendor_id": vendor_id, "product_id": product_id, "value": value }),
        )
        .await
        .map_err(message)
}

#[tauri::command]
async fn audio_list() -> Result<Vec<AudioDevice>, String> {
    client()
        .await?
        .call("audio.list", Value::Null)
        .await
        .map_err(message)
}

#[tauri::command]
async fn audio_set(id: String, value: AudioValue) -> Result<Vec<AudioDevice>, String> {
    client()
        .await?
        .call("audio.set", json!({ "id": id, "value": value }))
        .await
        .map_err(message)
}

#[tauri::command]
async fn device_inputs(vendor_id: u16, product_id: u16) -> Result<Value, String> {
    client()
        .await?
        .call(
            "device.inputs",
            serde_json::json!({ "vendor_id": vendor_id, "product_id": product_id }),
        )
        .await
        .map_err(message)
}

#[tauri::command]
async fn audio_levels() -> Result<Vec<AudioLevel>, String> {
    client()
        .await?
        .call("audio.levels", Value::Null)
        .await
        .map_err(message)
}

#[tauri::command]
async fn audio_formats(id: String) -> Result<Vec<AudioFormat>, String> {
    client()
        .await?
        .call("audio.formats", json!({ "id": id }))
        .await
        .map_err(message)
}

/// Stops the background service before an update, so the installer can replace its program
/// file, and keeps it stopped until the app restarts.
#[tauri::command]
async fn prepare_update() -> Result<(), String> {
    UPDATING.store(true, Ordering::SeqCst);
    let endpoint = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    if let Ok(mut client) = Client::connect(&endpoint).await {
        let _: Result<bool, _> = client.call(METHOD_SERVICE_SHUTDOWN, Value::Null).await;
    }
    // Wait until nothing answers any more (the process has exited), for up to five seconds.
    for _ in 0..50 {
        if Client::connect(&endpoint).await.is_err() {
            break;
        }
        tokio_sleep(std::time::Duration::from_millis(100)).await;
    }
    // A little longer for Windows to release the file.
    tokio_sleep(std::time::Duration::from_millis(400)).await;
    Ok(())
}

/// Lets the app use the service again if an update failed or was cancelled.
#[tauri::command]
fn cancel_update() {
    UPDATING.store(false, Ordering::SeqCst);
}

async fn tokio_sleep(d: std::time::Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // Remember the window's size and place. Whether it is visible is decided at start-up
        // (hidden when started at sign-in), so that part is not restored.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            tray::install(app.handle())?;
            // Started at sign-in: stay in the tray. Otherwise show the window (it starts hidden
            // so it never flashes before the app has drawn).
            if !std::env::args().any(|a| a == "--minimized") {
                tray::show_main(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_devices,
            service_status,
            device_controls,
            device_set,
            prepare_update,
            cancel_update,
            audio_list,
            audio_set,
            audio_formats,
            audio_levels,
            device_inputs,
            tray::set_close_to_tray,
            tray::update_tray_outputs
        ])
        .run(tauri::generate_context!())
        .expect("error while running the AnyGear app");
}
