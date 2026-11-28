//! `anygeard`: the AnyGear background service for the current user.

use std::process::ExitCode;
use std::sync::Arc;

use anygear_core::remembering::Remembering;
use anygear_core::store::{self, Store};
use anygear_core::{HidControls, HidDiscovery};
use anygear_daemon::{serve, Context, ServeError};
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

    let Some(settings) = store::default_path() else {
        eprintln!("anygeard: could not work out where to keep settings");
        return ExitCode::from(1);
    };
    // Remembering keeps sleeping wireless devices editable (see remembering.rs).
    let controls = Remembering::new(HidControls::new(Store::new(settings)));
    let ctx = Context::full(
        Arc::new(HidDiscovery),
        Arc::new(controls),
        Arc::from(anygear_core::audio::system()),
        Some(Arc::new(|| std::process::exit(0))),
    );
    match serve(endpoint, ctx).await {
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
