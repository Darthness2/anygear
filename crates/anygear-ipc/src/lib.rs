//! How AnyGear clients talk to the background service.
//!
//! Messages are JSON-RPC 2.0, one JSON document per line, over a named pipe on Windows and a
//! Unix domain socket on Linux and macOS.

pub mod client;
pub mod endpoint;
pub mod launch;
mod owner;
pub mod protocol;

pub use client::{Client, ClientError};
pub use endpoint::Endpoint;
pub use launch::{connect_or_start, find_daemon, ConnectError};
pub use protocol::{
    DeviceRef, Request, Response, RpcError, ServiceStatus, DEVICE_ERROR, DEVICE_NOT_FOUND,
    INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, METHOD_AUDIO_LIST, METHOD_AUDIO_SET,
    METHOD_DEVICES_LIST, METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_NOT_FOUND,
    METHOD_SERVICE_SHUTDOWN, METHOD_SERVICE_STATUS, PARSE_ERROR,
};
