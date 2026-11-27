//! How AnyGear clients talk to the background service.
//!
//! Messages are JSON-RPC 2.0, one JSON document per line, over a named pipe on Windows and a
//! Unix domain socket on Linux and macOS.

pub mod client;
pub mod endpoint;
pub mod launch;
pub mod protocol;

pub use client::{Client, ClientError};
pub use endpoint::Endpoint;
pub use launch::{connect_or_start, find_daemon, ConnectError};
pub use protocol::{
    Request, Response, RpcError, ServiceStatus, INTERNAL_ERROR, INVALID_REQUEST,
    METHOD_DEVICES_LIST, METHOD_NOT_FOUND, METHOD_SERVICE_STATUS, PARSE_ERROR,
};
