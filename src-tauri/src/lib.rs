//! The AnyGear desktop app. It never opens a device: every command goes through the service.

use anygear_core::PhysicalDevice;
use anygear_ipc::{
    connect_or_start, find_daemon, Client, Endpoint, ServiceStatus, METHOD_DEVICES_LIST,
    METHOD_SERVICE_STATUS,
};
use serde_json::Value;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![list_devices, service_status])
        .run(tauri::generate_context!())
        .expect("error while running the AnyGear app");
}
