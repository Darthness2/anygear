//! Fetches Equalizer APO's installer and hands over to `apo_setup` in `anygear-core`, which asks
//! Windows for permission and does the rest.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anygear_core::audio::apo_setup;
use anygear_ipc::find_daemon;

static RUNNING: AtomicBool = AtomicBool::new(false);

pub async fn set_up(id: String) -> Result<bool, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("The equaliser is already being set up.".into());
    }
    let result = work(id).await;
    RUNNING.store(false, Ordering::SeqCst);
    result
}

async fn work(id: String) -> Result<bool, String> {
    let anygeard = find_daemon().ok_or("The AnyGear service is missing. Install AnyGear again.")?;
    let installer = if apo_setup::needs_installer() {
        let bytes = download().await.map_err(|e| {
            format!("Couldn't download Equalizer APO. Check your internet connection and try again. ({e})")
        })?;
        if !apo_setup::is_installer(&bytes) {
            return Err(
                "The Equalizer APO download isn't the file AnyGear expects, so it wasn't run."
                    .into(),
            );
        }
        let file = tempfile::Builder::new()
            .prefix("anygear-equalizer-apo-")
            .suffix(".exe")
            .tempfile()
            .and_then(|mut f| f.write_all(&bytes).map(|()| f))
            .map_err(|e| format!("Couldn't save the Equalizer APO download: {e}"))?;
        // Closed, so the setup can read it, and deleted once this is dropped.
        Some(file.into_temp_path())
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || {
        apo_setup::start(&anygeard, &id, installer.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn download() -> Result<Vec<u8>, reqwest::Error> {
    // The updater's choice too. An error only means one is set already.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let response = reqwest::Client::builder()
        .user_agent(concat!("AnyGear/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .build()?
        .get(apo_setup::URL)
        .send()
        .await?
        .error_for_status()?;
    Ok(response.bytes().await?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run by hand on Windows: `cargo test -p anygear-app -- --ignored equalizer_apo`.
    #[test]
    #[ignore = "downloads 12 MB from SourceForge"]
    fn the_equalizer_apo_download_is_still_the_file_expected() {
        let bytes = tauri::async_runtime::block_on(download()).unwrap();
        assert!(apo_setup::is_installer(&bytes), "{} bytes", bytes.len());
    }
}
