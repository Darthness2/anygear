//! `anygeard`: the AnyGear background service for the current user.

use std::process::ExitCode;
use std::sync::Arc;

use anygear_core::HidDiscovery;
use anygear_daemon::{serve, ServeError};
use anygear_ipc::Endpoint;

#[tokio::main]
async fn main() -> ExitCode {
    let endpoint = match Endpoint::default_for_user() {
        Ok(endpoint) => endpoint,
        Err(e) => {
            eprintln!("anygeard: could not work out where to listen: {e}");
            return ExitCode::from(1);
        }
    };

    match serve(endpoint, Arc::new(HidDiscovery)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(ServeError::AlreadyRunning) => {
            eprintln!("anygeard is already running");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("anygeard: {e}");
            ExitCode::from(1)
        }
    }
}
