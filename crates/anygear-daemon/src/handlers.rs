//! Turns one line from a client into one reply.

use std::sync::Arc;

use anygear_core::{group_devices, Discovery};
use anygear_ipc::{
    Request, Response, ServiceStatus, INTERNAL_ERROR, INVALID_REQUEST, METHOD_DEVICES_LIST,
    METHOD_NOT_FOUND, METHOD_SERVICE_STATUS, PARSE_ERROR,
};
use serde_json::Value;

/// Answers one request line. Never fails: every problem becomes an error reply, so one bad
/// message cannot end a connection.
pub async fn handle_line(line: &str, discovery: &Arc<dyn Discovery>) -> Response {
    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(e) => return Response::err(None, PARSE_ERROR, format!("invalid JSON: {e}")),
    };
    let id = value.get("id").and_then(Value::as_u64);
    let request: Request = match serde_json::from_value(value) {
        Ok(request) => request,
        Err(e) => return Response::err(id, INVALID_REQUEST, format!("invalid request: {e}")),
    };

    match request.method.as_str() {
        METHOD_DEVICES_LIST => list_devices(request.id, discovery).await,
        METHOD_SERVICE_STATUS => reply(
            request.id,
            &ServiceStatus {
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
        ),
        other => Response::err(
            Some(request.id),
            METHOD_NOT_FOUND,
            format!("unknown method: {other}"),
        ),
    }
}

async fn list_devices(id: u64, discovery: &Arc<dyn Discovery>) -> Response {
    // Enumerating HID devices blocks, so it runs off the async threads.
    let discovery = Arc::clone(discovery);
    match tokio::task::spawn_blocking(move || discovery.enumerate()).await {
        Ok(Ok(interfaces)) => reply(id, &group_devices(&interfaces)),
        Ok(Err(e)) => Response::err(Some(id), INTERNAL_ERROR, e.to_string()),
        Err(e) => Response::err(
            Some(id),
            INTERNAL_ERROR,
            format!("device discovery failed: {e}"),
        ),
    }
}

fn reply<T: serde::Serialize>(id: u64, result: &T) -> Response {
    match serde_json::to_value(result) {
        Ok(value) => Response::ok(id, value),
        Err(e) => Response::err(Some(id), INTERNAL_ERROR, e.to_string()),
    }
}
