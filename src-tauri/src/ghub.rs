//! Importing profiles from Logitech G HUB: finds its settings file, reads it and adds the
//! profiles someone picks to a device. `anygear_core::ghub` does the converting, and the service
//! checks every setting before it keeps a profile. Nothing is sent to the device here.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anygear_core::ghub::{convert, Converted};
use anygear_core::macros::Macro;
use anygear_core::profiles::{now, Profile, ProfileList, FORMAT};
use anygear_core::store::device_key;
use anygear_core::{ControlsState, DeviceControls};
use anygear_ipc::METHOD_DEVICE_CONTROLS;
use serde::Serialize;
use serde_json::{json, Value};

use crate::{client, message};

/// G HUB's settings are well under a megabyte of text; the file also holds its pictures.
const MAX_FILE: u64 = 512 * 1024 * 1024;

/// The file picked by hand, when G HUB's own place has none (another computer's, say). Kept
/// here so the page can only import from a file someone chose.
static PICKED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where G HUB keeps its settings on this computer.
fn usual_place() -> Option<PathBuf> {
    let dir = if cfg!(target_os = "macos") {
        dirs::data_dir()?.join("lghub")
    } else if cfg!(windows) {
        dirs::data_local_dir()?.join("LGHUB")
    } else {
        return None;
    };
    Some(dir.join("settings.db"))
}

/// G HUB's settings as the text it keeps. Works on a copy, so G HUB can be running and its
/// own files are only ever read; the copy is deleted straight after.
fn settings(path: &Path) -> Result<String, String> {
    const UNREADABLE: &str = "G HUB's settings couldn't be read. Close G HUB, then try again.";
    let size = std::fs::metadata(path).map_err(|_| UNREADABLE)?.len();
    if size > MAX_FILE {
        return Err("That file is too large to be G HUB's settings.".into());
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let copy = dir.path().join("settings.db");
    std::fs::copy(path, &copy).map_err(|_| UNREADABLE)?;
    // What G HUB changed lately is in a second file until it tidies up.
    let beside = |p: &Path| {
        let mut name = p.as_os_str().to_owned();
        name.push("-wal");
        PathBuf::from(name)
    };
    let recent = beside(path);
    if recent.exists() {
        std::fs::copy(&recent, beside(&copy)).map_err(|_| UNREADABLE)?;
    }
    let read = || -> rusqlite::Result<Vec<u8>> {
        let db = rusqlite::Connection::open(&copy)?;
        db.query_row(
            "SELECT CAST(file AS BLOB) FROM data ORDER BY _id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
    };
    let bytes = read().map_err(|e| match e {
        rusqlite::Error::SqliteFailure(..) => {
            "That isn't a G HUB settings file AnyGear can read.".to_string()
        }
        _ => UNREADABLE.to_string(),
    })?;
    String::from_utf8(bytes).map_err(|_| UNREADABLE.into())
}

/// A G HUB profile as the page lists it.
#[derive(Serialize)]
struct Listed {
    id: String,
    name: String,
    app: Option<String>,
    brought: Vec<String>,
    left: Vec<String>,
}

async fn from_file(
    path: PathBuf,
    vendor_id: u16,
    product_id: u16,
    only: Option<Vec<String>>,
) -> Result<(Vec<Converted>, Vec<Macro>), String> {
    let mut client = client().await?;
    let controls: Option<DeviceControls> = client
        .call(
            METHOD_DEVICE_CONTROLS,
            json!({ "vendor_id": vendor_id, "product_id": product_id }),
        )
        .await
        .map_err(message)?;
    let controls = controls.ok_or("AnyGear can't change settings on this device yet.")?;
    let ControlsState::Ready { capabilities } = controls.state else {
        return Err("Switch the device on or wake it, then try again.".into());
    };
    let list: Value = client
        .call("macros.list", Value::Null)
        .await
        .map_err(message)?;
    let kept: Vec<Macro> =
        serde_json::from_value(list["macros"].clone()).map_err(|e| e.to_string())?;
    let found = tauri::async_runtime::spawn_blocking({
        let kept = kept.clone();
        move || {
            let text = settings(&path)?;
            convert(
                &text,
                &controls.definition,
                &capabilities,
                &kept,
                only.as_deref(),
            )
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok((found, kept))
}

fn picked() -> Option<PathBuf> {
    PICKED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The G HUB profiles with settings for this device. Looks where G HUB keeps them, or with
/// `pick` asks for the file. `None` when there is no such file, or the person cancels.
#[tauri::command]
pub async fn ghub_read(
    app: tauri::AppHandle,
    vendor_id: u16,
    product_id: u16,
    pick: bool,
) -> Result<Option<Value>, String> {
    let chosen = if pick {
        use tauri_plugin_dialog::DialogExt;
        let file = tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Choose G HUB's settings.db")
                .add_filter("G HUB settings", &["db"])
                .blocking_pick_file()
        })
        .await
        .map_err(|e| e.to_string())?;
        let Some(file) = file else { return Ok(None) };
        Some(
            file.into_path()
                .map_err(|e| format!("That file can't be opened: {e}"))?,
        )
    } else {
        None
    };
    let Some(path) = chosen
        .clone()
        .or_else(|| usual_place().filter(|p| p.exists()))
    else {
        return Ok(None);
    };
    let (found, _) = from_file(path, vendor_id, product_id, None).await?;
    *PICKED.lock().unwrap_or_else(|e| e.into_inner()) = chosen;
    let listed: Vec<Listed> = found
        .into_iter()
        .map(|c| Listed {
            id: c.id,
            name: c.name,
            app: c.app,
            brought: c.brought,
            left: c.left,
        })
        .collect();
    serde_json::to_value(listed)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Adds the G HUB profiles with these ids to the device, with the macros they play, and with
/// `link` makes their apps switch to them. Returns the device's profiles afterwards.
#[tauri::command]
pub async fn ghub_import(
    vendor_id: u16,
    product_id: u16,
    ids: Vec<String>,
    link: bool,
) -> Result<Value, String> {
    let path = picked()
        .or_else(usual_place)
        .ok_or("G HUB's settings weren't found.")?;
    let (found, kept) = from_file(path, vendor_id, product_id, Some(ids)).await?;
    let mut client = client().await?;
    let device = json!({ "vendor_id": vendor_id, "product_id": product_id });
    let with = |more: Value| {
        let mut params = device.clone();
        if let (Some(p), Value::Object(more)) = (params.as_object_mut(), more) {
            p.extend(more);
        }
        params
    };
    let mut list: ProfileList = client
        .call("profiles.list", device.clone())
        .await
        .map_err(message)?;
    let mut saved = kept;
    for c in found.into_iter().filter(|c| !c.values.is_empty()) {
        // Macros first: a profile whose buttons play nothing is worse than a spare macro.
        for m in c.macros {
            if !saved.contains(&m) {
                let _: Value = client
                    .call("macros.save", json!({ "macro": m }))
                    .await
                    .map_err(message)?;
                saved.push(m);
            }
        }
        let profile = Profile {
            format: FORMAT,
            name: c.name,
            device: device_key(vendor_id, product_id),
            saved_at: now(),
            values: c.values,
        };
        let after: ProfileList = client
            .call("profiles.import", with(json!({ "profile": profile })))
            .await
            .map_err(message)?;
        // The service gives it another name when its own is taken.
        let name = after
            .profiles
            .iter()
            .map(|p| &p.name)
            .find(|n| !list.profiles.iter().any(|p| p.name == **n))
            .cloned();
        list = after;
        if let (true, Some(app), Some(name)) = (link, c.app, name) {
            list = client
                .call(
                    "profiles.link_app",
                    with(json!({ "app": app, "name": name })),
                )
                .await
                .map_err(message)?;
        }
    }
    serde_json::to_value(list).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_ghub_wrote_last_even_while_it_is_open() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.db");
        // Like G HUB: write-ahead logging, and the file still open.
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE data(_id INTEGER PRIMARY KEY, file BLOB NOT NULL);
             INSERT INTO data(file) VALUES ('{\"old\":1}');
             PRAGMA wal_checkpoint(TRUNCATE);
             INSERT INTO data(file) VALUES ('{\"new\":1}');",
        )
        .unwrap();
        assert_eq!(settings(&path).unwrap(), "{\"new\":1}");
    }

    #[test]
    fn other_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.db");
        std::fs::write(&path, "not a database, just some text in a file").unwrap();
        assert!(settings(&path).is_err());
        assert!(settings(&dir.path().join("missing.db")).is_err());
    }
}
