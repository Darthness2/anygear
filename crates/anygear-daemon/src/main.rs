//! `anygeard`: the AnyGear background service for the current user.

use std::process::ExitCode;
use std::sync::Arc;

use anygear_core::macros::Macros;
use anygear_core::profiles::Profiles;
use anygear_core::remembering::Remembering;
use anygear_core::store::{self, Store};
use anygear_core::{HidControls, HidDiscovery};
use anygear_daemon::{log, serve, watch_apps, watch_macro_keys, Context, ServeError};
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
    log::init(log::path_for(&settings));
    log::line(&format!("started, version {}", env!("CARGO_PKG_VERSION")));
    let profiles_dir = settings
        .parent()
        .map(|dir| dir.join("profiles"))
        .unwrap_or_else(|| "profiles".into());
    // Remembering keeps sleeping wireless devices editable (see remembering.rs). The controls
    // keep each device's original settings before AnyGear first changes it.
    let controls = Remembering::new(
        HidControls::new(Store::new(settings.clone())).with_profiles(Profiles::new(&profiles_dir)),
    );
    let ctx = Context::full(
        Arc::new(HidDiscovery),
        Arc::new(controls),
        Arc::from(anygear_core::audio::system(
            settings.with_file_name("equalizer.json"),
        )),
        Some(Arc::new(|| std::process::exit(0))),
    )
    .with_profiles(Profiles::new(&profiles_dir))
    .with_macros(Macros::new(settings.with_file_name("macros.json")));
    watch_apps(Arc::clone(&ctx));
    watch_macro_keys(Arc::clone(&ctx));
    match serve(endpoint, ctx).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(ServeError::AlreadyRunning) => {
            eprintln!("anygeard is already running");
            ExitCode::from(2)
        }
        Err(e) => {
            log::line(&format!("stopped: {e}"));
            ExitCode::from(1)
        }
    }
}
