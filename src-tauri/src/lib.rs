//! The AnyGear desktop app. It never opens a device: every command goes through the service.

use anygear_core::audio::{AudioDevice, AudioValue};
use anygear_core::{CapabilityValue, DeviceControls, PhysicalDevice};
use anygear_ipc::{
    connect_or_start, find_daemon, Client, ClientError, Endpoint, ServiceStatus,
    METHOD_DEVICES_LIST, METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_SERVICE_SHUTDOWN,
    METHOD_SERVICE_STATUS,
};
use serde_json::{json, Value};

/// Device errors from the service are already written for people; pass them through as-is.
fn message(e: ClientError) -> String {
    match e {
        ClientError::Rpc { message, .. } => message,
        other => other.to_string(),
    }
}

/// Connects to the current user's service, starting it if it isn't running.
async fn client() -> Result<Client, String> {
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

/// Stops the background service before an update, so the installer can replace its program
/// file. If the service isn't running there's nothing to stop. The app starts it again after it
/// restarts.
#[tauri::command]
async fn prepare_update() -> Result<(), String> {
    let endpoint = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    if let Ok(mut client) = Client::connect(&endpoint).await {
        let _: Result<bool, _> = client.call(METHOD_SERVICE_SHUTDOWN, Value::Null).await;
        // Give it a moment to exit and release its file.
        tokio_sleep(std::time::Duration::from_millis(600)).await;
    }
    Ok(())
}

async fn tokio_sleep(d: std::time::Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            list_devices,
            service_status,
            device_controls,
            device_set,
            prepare_update,
            audio_list,
            audio_set
        ])
        .run(tauri::generate_context!())
        .expect("error while running the AnyGear app");
}
