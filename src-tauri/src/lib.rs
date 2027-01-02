//! The AnyGear desktop app. It never opens a device: every command goes through the service.

#[cfg(windows)]
mod equalizer_setup;
mod games;
mod ghub;
mod tray;

use anygear_core::audio::equalizer::{EqualizerState, Setting};
use anygear_core::audio::{AudioDevice, AudioFormat, AudioLevel, AudioValue};
use anygear_core::{CapabilityValue, DeviceControls, PhysicalDevice};
use anygear_ipc::{
    connect_or_start, find_daemon, Client, ClientError, Endpoint, ServiceStatus,
    METHOD_DEVICES_LIST, METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_SERVICE_SHUTDOWN,
    METHOD_SERVICE_STATUS,
};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

/// Device errors from the service are already written for people; pass them through as-is.
pub(crate) fn message(e: ClientError) -> String {
    match e {
        ClientError::Rpc { message, .. } => message,
        other => other.to_string(),
    }
}

/// Set once an update starts. From then on the app must not start the service again: the
/// installer needs to replace its program file, and the app's regular refreshes would otherwise
/// restart it within a couple of seconds (the cause of "Error opening file for writing").
static UPDATING: AtomicBool = AtomicBool::new(false);

/// Connects to the current user's service, starting it if it isn't running.
pub(crate) async fn client() -> Result<Client, String> {
    if UPDATING.load(Ordering::SeqCst) {
        return Err("AnyGear is updating.".into());
    }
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

#[tauri::command]
async fn device_controls(
    vendor_id: u16,
    product_id: u16,
) -> Result<Option<DeviceControls>, String> {
    client()
        .await?
        .call(
            METHOD_DEVICE_CONTROLS,
            json!({ "vendor_id": vendor_id, "product_id": product_id }),
        )
        .await
        .map_err(message)
}

#[tauri::command]
async fn device_set(
    vendor_id: u16,
    product_id: u16,
    value: CapabilityValue,
) -> Result<DeviceControls, String> {
    client()
        .await?
        .call(
            METHOD_DEVICE_SET,
            json!({ "vendor_id": vendor_id, "product_id": product_id, "value": value }),
        )
        .await
        .map_err(message)
}

#[tauri::command]
async fn audio_list() -> Result<Vec<AudioDevice>, String> {
    client()
        .await?
        .call("audio.list", Value::Null)
        .await
        .map_err(message)
}

#[tauri::command]
async fn audio_set(id: String, value: AudioValue) -> Result<Vec<AudioDevice>, String> {
    client()
        .await?
        .call("audio.set", json!({ "id": id, "value": value }))
        .await
        .map_err(message)
}

#[tauri::command]
async fn device_inputs(vendor_id: u16, product_id: u16) -> Result<Value, String> {
    client()
        .await?
        .call(
            "device.inputs",
            serde_json::json!({ "vendor_id": vendor_id, "product_id": product_id }),
        )
        .await
        .map_err(message)
}

#[tauri::command]
async fn device_lights(vendor_id: u16, product_id: u16, count: u8) -> Result<Value, String> {
    client()
        .await?
        .call(
            "device.lights",
            serde_json::json!({ "vendor_id": vendor_id, "product_id": product_id, "count": count }),
        )
        .await
        .map_err(message)
}

/// Has a wheel base centre ("center") or restart ("restart") itself.
#[tauri::command]
async fn device_wheel_action(
    vendor_id: u16,
    product_id: u16,
    action: String,
) -> Result<Value, String> {
    client()
        .await?
        .call(
            "device.wheel_action",
            serde_json::json!({ "vendor_id": vendor_id, "product_id": product_id, "action": action }),
        )
        .await
        .map_err(message)
}

/// Shows a picture on a keyboard's screen: one bit per dot, row by row.
#[tauri::command]
async fn device_screen(vendor_id: u16, product_id: u16, picture: Vec<u8>) -> Result<Value, String> {
    client()
        .await?
        .call(
            "device.screen",
            serde_json::json!({ "vendor_id": vendor_id, "product_id": product_id, "picture": picture }),
        )
        .await
        .map_err(message)
}

#[tauri::command]
async fn audio_levels() -> Result<Vec<AudioLevel>, String> {
    client()
        .await?
        .call("audio.levels", Value::Null)
        .await
        .map_err(message)
}

/// Reads an output's equaliser, or changes it when `setting` is given.
#[tauri::command]
async fn audio_equalizer(id: String, setting: Option<Setting>) -> Result<EqualizerState, String> {
    client()
        .await?
        .call("audio.equalizer", json!({ "id": id, "setting": setting }))
        .await
        .map_err(message)
}

/// Gets Equalizer APO working for an output, installing it first if need be. True means the PC
/// must restart before it works.
#[tauri::command]
async fn set_up_equalizer(id: String) -> Result<bool, String> {
    #[cfg(windows)]
    return equalizer_setup::set_up(id).await;
    #[cfg(not(windows))]
    {
        let _ = id;
        Err("This computer needs no setup for the equaliser.".into())
    }
}

#[tauri::command]
async fn audio_formats(id: String) -> Result<Vec<AudioFormat>, String> {
    client()
        .await?
        .call("audio.formats", json!({ "id": id }))
        .await
        .map_err(message)
}

/// Lists, saves, applies, renames or deletes a device's profiles through the service.
#[tauri::command]
async fn profiles_call(
    method: String,
    vendor_id: u16,
    product_id: u16,
    name: Option<String>,
    to: Option<String>,
    app: Option<String>,
) -> Result<Value, String> {
    // "export" here only reads a profile back (the app shows what the original was).
    const METHODS: [&str; 9] = [
        "list",
        "save",
        "apply",
        "rename",
        "delete",
        "export",
        "link_app",
        "unlink_app",
        "set_fallback",
    ];
    if !METHODS.contains(&method.as_str()) {
        return Err("Unknown profile action.".into());
    }
    client()
        .await?
        .call(
            &format!("profiles.{method}"),
            json!({
                "vendor_id": vendor_id,
                "product_id": product_id,
                "name": name.unwrap_or_default(),
                "to": to.unwrap_or_default(),
                "app": app.unwrap_or_default(),
            }),
        )
        .await
        .map_err(message)
}

/// Macros: list, save, delete, or stop the one playing. Params pass through to the service,
/// which checks every macro before keeping it.
#[tauri::command]
async fn macros_call(method: String, params: Value) -> Result<Value, String> {
    const METHODS: [&str; 4] = ["list", "save", "delete", "stop"];
    if !METHODS.contains(&method.as_str()) {
        return Err("Unknown macro action.".into());
    }
    client()
        .await?
        .call(&format!("macros.{method}"), params)
        .await
        .map_err(message)
}

/// Other makers' apps that fight AnyGear over devices: list the running ones, or close one by
/// its name (the service only knows G HUB, Logitech Gaming Software and Synapse).
#[tauri::command]
async fn rivals_call(method: String, name: Option<String>) -> Result<Value, String> {
    let params = match method.as_str() {
        "list" => Value::Null,
        "close" => serde_json::json!({ "name": name.ok_or("Say which app to close.")? }),
        _ => return Err("Unknown action.".into()),
    };
    client()
        .await?
        .call(&format!("rivals.{method}"), params)
        .await
        .map_err(message)
}

/// The app in front and the apps seen lately, for linking apps to profiles.
#[tauri::command]
async fn apps_recent() -> Result<Value, String> {
    client()
        .await?
        .call("apps.recent", Value::Null)
        .await
        .map_err(message)
}

/// A guided device report for the evidence library: the plan of safe checks, one change (or
/// putting it back), or the finished report. Changes go through the service's usual `set`.
#[tauri::command]
async fn report_call(
    method: String,
    vendor_id: u16,
    product_id: u16,
    value: Option<Value>,
    checks: Option<Value>,
    notes: Option<String>,
) -> Result<Value, String> {
    let mut params = json!({ "vendor_id": vendor_id, "product_id": product_id });
    let method = match method.as_str() {
        "plan" => "device.report_plan",
        "check" => {
            params["value"] = value.ok_or("Expected a value.")?;
            "device.report_check"
        }
        "report" => {
            params["checks"] = checks.ok_or("Expected the checks.")?;
            if let Some(notes) = notes {
                params["notes"] = notes.into();
            }
            "device.report"
        }
        _ => return Err("Unknown report action.".into()),
    };
    client().await?.call(method, params).await.map_err(message)
}

/// Measuring a wheel's force feedback (`begin`, `step` with a `level`, `end`) and making the
/// LUT from the run (`lut` with the `steps`).
#[tauri::command]
async fn ffb_call(
    method: String,
    vendor_id: u16,
    product_id: u16,
    level: Option<f32>,
    steps: Option<Value>,
) -> Result<Value, String> {
    let mut params = json!({ "vendor_id": vendor_id, "product_id": product_id });
    let method = match method.as_str() {
        "begin" => "device.ffb_begin",
        "step" => {
            params["level"] = level.ok_or("Expected a level.")?.into();
            "device.ffb_step"
        }
        "end" => "device.ffb_end",
        "lut" => {
            params = json!({ "steps": steps.ok_or("Expected the steps.")? });
            "ffb.lut"
        }
        _ => return Err("Unknown force feedback action.".into()),
    };
    client().await?.call(method, params).await.map_err(message)
}

/// The racing games AnyGear can put a LUT in, and whether each will use one.
#[tauri::command]
async fn games_list() -> Result<Vec<games::GameStatus>, String> {
    tauri::async_runtime::spawn_blocking(|| games::all(&games::Places::here()))
        .await
        .map_err(|e| e.to_string())
}

/// The LUT files already in the games' settings folders.
#[tauri::command]
async fn games_luts() -> Result<Vec<games::GameLut>, String> {
    tauri::async_runtime::spawn_blocking(|| games::luts(&games::Places::here()))
        .await
        .map_err(|e| e.to_string())
}

/// Renames (`rename`, with `to`) or deletes (`delete`) a LUT file in a game's folder.
#[tauri::command]
async fn games_file(
    method: String,
    game: String,
    file: String,
    to: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = games::Places::here();
        match method.as_str() {
            "delete" => games::delete_lut(&p, &game, &file),
            "rename" => games::rename_lut(&p, &game, &file, to.as_deref().unwrap_or("")),
            _ => Err("Unknown action.".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Shows a game's LUT file in the file manager, selected where the system can.
#[tauri::command]
async fn games_reveal(game: String, file: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = games::lut_path(&games::Places::here(), &game, &file)?;
        reveal(&path).map_err(|e| format!("Couldn't open the folder: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn reveal(path: &std::path::Path) -> std::io::Result<()> {
    use std::process::Command;
    #[cfg(target_os = "windows")]
    {
        // Explorer wants `/select,"C:\path"` exactly, which normal argument quoting breaks.
        use std::os::windows::process::CommandExt;
        Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    Command::new("open").arg("-R").arg(path).spawn()?;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .spawn()?;
    Ok(())
}

/// Puts a LUT in a game's settings (`install`), points Assetto Corsa at a LUT already in its
/// folder (`use`, with the file's own name) or puts back what was there (`remove`).
#[tauri::command]
async fn games_call(
    method: String,
    game: String,
    text: Option<String>,
    file: String,
) -> Result<games::GameStatus, String> {
    if let Some(text) = &text {
        if !is_lut(text) {
            return Err("That isn't a LUT.".into());
        }
    }
    let file = if method == "use" {
        file
    } else {
        lut_file_name(&file)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let p = games::Places::here();
        match (method.as_str(), game.as_str()) {
            ("install", "assetto_corsa") => {
                games::install_assetto_corsa(&p, text.as_deref().unwrap_or(""), &file)
            }
            ("install", "beamng") => games::install_beamng(&p, text.as_deref().unwrap_or("")),
            ("use", "assetto_corsa") => games::use_assetto_corsa(&p, &file),
            ("remove", "assetto_corsa") => games::remove_assetto_corsa(&p, &file),
            ("remove", "beamng") => games::remove_beamng(&p),
            _ => Err("Unknown game action.".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lines of `number|number`, at most 16 KB, starting at 0|0: what AnyGear makes.
fn is_lut(text: &str) -> bool {
    text.len() <= 16 * 1024
        && text.starts_with("0.000|0.000")
        && text.lines().all(|l| {
            l.split_once('|')
                .is_some_and(|(a, b)| a.parse::<f32>().is_ok() && b.parse::<f32>().is_ok())
        })
}

/// A safe `.lut` file name: letters, digits, dashes and underscores only.
fn lut_file_name(name: &str) -> String {
    let stem: String = name
        .trim_end_matches(".lut")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let stem = stem.trim_matches('-');
    format!("{}.lut", if stem.is_empty() { "wheel" } else { stem })
}

/// Saves a force feedback LUT to a file the person picks; false when they cancel. Only lines of
/// `number|number` are written.
#[tauri::command]
async fn lut_save(app: tauri::AppHandle, text: String, name: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let is_lut = text.len() <= 16 * 1024
        && text.lines().all(|l| {
            l.split_once('|')
                .is_some_and(|(a, b)| a.parse::<f32>().is_ok() && b.parse::<f32>().is_ok())
        });
    if !is_lut {
        return Err("That isn't a LUT.".into());
    }
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_()".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let default = format!("{}.lut", safe.trim());
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = app
            .dialog()
            .file()
            .set_title("Save force feedback LUT")
            .set_file_name(&default)
            .add_filter("Force feedback LUT", &["lut"])
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = path
            .into_path()
            .map_err(|e| format!("That location can't be used: {e}"))?;
        std::fs::write(&path, text).map_err(|e| format!("Couldn't save the LUT: {e}"))?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Saves a device report to a file the person picks; false when they cancel. Only a JSON
/// object of a report's size is written.
#[tauri::command]
async fn report_save(app: tauri::AppHandle, text: String, name: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    if text.len() > 64 * 1024 || !serde_json::from_str::<Value>(&text).is_ok_and(|v| v.is_object())
    {
        return Err("That isn't a device report.".into());
    }
    let default = file_name(&name);
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = app
            .dialog()
            .file()
            .set_title("Save device report")
            .set_file_name(&default)
            .add_filter("Device report", &["json"])
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = path
            .into_path()
            .map_err(|e| format!("That location can't be used: {e}"))?;
        std::fs::write(&path, text).map_err(|e| format!("Couldn't save the report: {e}"))?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A file name for a profile: letters, digits, spaces, dashes and brackets only.
fn file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_()".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("{} (AnyGear).json", safe.trim())
}

/// Saves a profile to a file the person picks. False when they cancel.
#[tauri::command]
async fn profile_export(
    app: tauri::AppHandle,
    vendor_id: u16,
    product_id: u16,
    name: String,
) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let profile: Value = client()
        .await?
        .call(
            "profiles.export",
            json!({ "vendor_id": vendor_id, "product_id": product_id, "name": name }),
        )
        .await
        .map_err(message)?;
    let text = serde_json::to_string_pretty(&profile).map_err(|e| e.to_string())?;
    let default = file_name(&name);
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = app
            .dialog()
            .file()
            .set_title("Export profile")
            .set_file_name(&default)
            .add_filter("AnyGear profile", &["json"])
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = path
            .into_path()
            .map_err(|e| format!("That location can't be used: {e}"))?;
        std::fs::write(&path, text).map_err(|e| format!("The profile couldn't be saved: {e}"))?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Adds a profile from a file the person picks. `None` when they cancel; otherwise the device's
/// profiles afterwards. The service checks every setting in it before adding it.
#[tauri::command]
async fn profile_import(
    app: tauri::AppHandle,
    vendor_id: u16,
    product_id: u16,
) -> Result<Option<Value>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Import profile")
            .add_filter("AnyGear profile", &["json"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|e| format!("That file can't be opened: {e}"))?;
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > 2 * 1024 * 1024 {
        return Err("That file is too large to be an AnyGear profile.".into());
    }
    let text =
        std::fs::read_to_string(&path).map_err(|e| format!("That file can't be read: {e}"))?;
    let profile: Value = serde_json::from_str(&text)
        .map_err(|_| "That file isn't an AnyGear profile.".to_string())?;
    client()
        .await?
        .call(
            "profiles.import",
            json!({ "vendor_id": vendor_id, "product_id": product_id, "profile": profile }),
        )
        .await
        .map(Some)
        .map_err(message)
}

/// Stops the background service before an update, so the installer can replace its program
/// file, and keeps it stopped until the app restarts.
#[tauri::command]
async fn prepare_update() -> Result<(), String> {
    UPDATING.store(true, Ordering::SeqCst);
    let endpoint = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    if let Ok(mut client) = Client::connect(&endpoint).await {
        let _: Result<bool, _> = client.call(METHOD_SERVICE_SHUTDOWN, Value::Null).await;
    }
    // Wait until nothing answers any more (the process has exited), for up to five seconds.
    for _ in 0..50 {
        if Client::connect(&endpoint).await.is_err() {
            break;
        }
        tokio_sleep(std::time::Duration::from_millis(100)).await;
    }
    // A little longer for Windows to release the file.
    tokio_sleep(std::time::Duration::from_millis(400)).await;
    Ok(())
}

/// Lets the app use the service again if an update failed or was cancelled.
#[tauri::command]
fn cancel_update() {
    UPDATING.store(false, Ordering::SeqCst);
}

/// Pages the app may open in the browser: AnyGear's own site and its GitHub project (bug
/// reports, the licence), and Equalizer APO's page, which the equaliser needs on Windows. Anything else is refused, so a link can never be turned into a way to
/// start another program.
const OPENABLE: &[&str] = &[
    "https://anygear.app/",
    "https://github.com/Darthness2/anygear/",
    "https://sourceforge.net/projects/equalizerapo/",
];

fn openable(url: &str) -> bool {
    OPENABLE.iter().any(|p| url.starts_with(p))
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c.is_control())
}

/// Opens one of AnyGear's pages in the default browser.
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    if !openable(&url) {
        return Err("AnyGear only opens its own pages.".into());
    }
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", &url]);
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        c.arg(&url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&url);
        c
    };
    command
        .spawn()
        .map(drop)
        .map_err(|e| format!("Couldn’t open your browser: {e}"))
}

async fn tokio_sleep(d: std::time::Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

/// Start at sign-in launches the app with `--minimized`: it stays in the tray.
fn opened_at_sign_in(args: &[String]) -> bool {
    args.iter().any(|a| a == "--minimized")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must come first. Opening AnyGear while it already runs (Start menu, desktop icon,
        // Finder) would otherwise start a second app with its own tray icon and window; instead
        // the new copy hands over to the running one, which shows its window, and exits.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !opened_at_sign_in(&args) {
                tray::show_main(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // Remember the window's size and place. Whether it is visible is decided at start-up
        // (hidden when started at sign-in), so that part is not restored.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            tray::install(app.handle())?;
            // Started at sign-in: stay in the tray. Otherwise show the window (it starts hidden
            // so it never flashes before the app has drawn).
            if !opened_at_sign_in(&std::env::args().collect::<Vec<_>>()) {
                tray::show_main(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_devices,
            service_status,
            device_controls,
            device_set,
            prepare_update,
            cancel_update,
            audio_list,
            audio_set,
            audio_formats,
            audio_equalizer,
            set_up_equalizer,
            audio_levels,
            device_inputs,
            device_lights,
            device_wheel_action,
            device_screen,
            profiles_call,
            apps_recent,
            macros_call,
            rivals_call,
            profile_export,
            profile_import,
            ghub::ghub_read,
            ghub::ghub_import,
            report_call,
            report_save,
            ffb_call,
            lut_save,
            games_list,
            games_luts,
            games_file,
            games_reveal,
            games_call,
            open_link,
            tray::set_close_to_tray,
            tray::update_tray_outputs
        ])
        .run(tauri::generate_context!())
        .expect("error while running the AnyGear app");
}

#[cfg(test)]
mod tests {
    use super::{openable, opened_at_sign_in};

    #[test]
    fn sign_in_launch_stays_in_the_tray() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(opened_at_sign_in(&args(&["anygear", "--minimized"])));
        assert!(!opened_at_sign_in(&args(&["anygear"])));
    }

    #[test]
    fn opens_only_anygears_own_pages() {
        assert!(openable(
            "https://github.com/Darthness2/anygear/issues/new?template=bug_report.yml&version=0.8.0"
        ));
        assert!(openable("https://anygear.app/privacy"));
        assert!(!openable("https://github.com/someone/else"));
        assert!(!openable("https://anygear.app.example.com/"));
        assert!(!openable("file:///C:/Windows/System32/calc.exe"));
        assert!(!openable("https://anygear.app/\" calc"));
    }
}
