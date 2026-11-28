//! JSON-RPC 2.0 message types and the method names the service understands.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const METHOD_DEVICES_LIST: &str = "devices.list";
pub const METHOD_SERVICE_STATUS: &str = "service.status";
pub const METHOD_DEVICE_CONTROLS: &str = "device.controls";
pub const METHOD_DEVICE_SET: &str = "device.set";
/// Asks the service to exit, so an update can replace its program file.
pub const METHOD_SERVICE_SHUTDOWN: &str = "service.shutdown";
pub const METHOD_AUDIO_LIST: &str = "audio.list";
pub const METHOD_AUDIO_SET: &str = "audio.set";

pub const PARSE_ERROR: i32 = -32700;
pub const INVALID_REQUEST: i32 = -32600;
pub const METHOD_NOT_FOUND: i32 = -32601;
pub const INTERNAL_ERROR: i32 = -32603;
/// A device could not do what was asked; the message is written for people.
pub const DEVICE_ERROR: i32 = -32000;
/// No connected device has the given ID.
pub const DEVICE_NOT_FOUND: i32 = -32001;
pub const INVALID_PARAMS: i32 = -32602;

/// Identifies a connected device in `device.*` requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRef {
    pub vendor_id: u16,
    pub product_id: u16,
}

const VERSION: &str = "2.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl Request {
    pub fn new(id: u64, method: &str, params: Value) -> Self {
        Self {
            jsonrpc: VERSION.to_string(),
            id,
            method: method.to_string(),
            params,
        }
    }
}

/// A reply. Exactly one of `result` and `error` is present; the other is left out of the JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    /// `None` when the request was too broken to read an id from.
    pub id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl Response {
    pub fn ok(id: u64, result: Value) -> Self {
        Self {
            jsonrpc: VERSION.to_string(),
            id: Some(id),
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Option<u64>, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: VERSION.to_string(),
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
}

/// The result of `service.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub version: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn request_round_trips() {
        let request = Request::new(7, METHOD_DEVICES_LIST, json!({"a": 1}));
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
    }

    #[test]
    fn request_params_default_to_null() {
        let request: Request =
            serde_json::from_str(r#"{"jsonrpc":"2.0","id":1,"method":"devices.list"}"#).unwrap();
        assert_eq!(request.method, "devices.list");
        assert_eq!(request.params, Value::Null);
    }

    #[test]
    fn ok_response_omits_error() {
        let value = serde_json::to_value(Response::ok(1, json!([]))).unwrap();
        assert_eq!(value["jsonrpc"], "2.0");
        assert!(value.get("result").is_some());
        assert!(value.get("error").is_none());
    }

    #[test]
    fn err_response_omits_result() {
        let value =
            serde_json::to_value(Response::err(Some(1), METHOD_NOT_FOUND, "no such method"))
                .unwrap();
        assert_eq!(value["error"]["code"], -32601);
        assert!(value.get("result").is_none());
    }

    #[test]
    fn err_response_without_id_serialises_null_id() {
        let value = serde_json::to_value(Response::err(None, PARSE_ERROR, "bad json")).unwrap();
        assert!(value["id"].is_null());
    }
}
