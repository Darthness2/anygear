//! The tray icon: shows AnyGear is running, reopens the window, switches the sound output, and
//! quits. Closing the window hides it to the tray when that setting is on (the default).

use std::sync::atomic::{AtomicBool, Ordering};

use anygear_core::audio::AudioValue;
use serde::Deserialize;
use serde_json::json;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, WindowEvent};

const TRAY: &str = "anygear";

/// Hide to the tray instead of quitting when the window closes. The app sets this from its
/// settings at start-up.
static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);

/// One sound output in the tray menu.
#[derive(Deserialize, Clone)]
pub struct TrayOutput {
    pub id: String,
    pub label: String,
    pub is_default: bool,
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_menu<R: Runtime>(app: &AppHandle<R>, outputs: &[TrayOutput]) -> tauri::Result<Menu<R>> {
    let open = MenuItem::with_id(app, "open", "Open AnyGear", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit AnyGear", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    if outputs.is_empty() {
        return Menu::with_items(app, &[&open, &sep, &quit]);
    }
    let items: Vec<CheckMenuItem<R>> = outputs
        .iter()
        .map(|o| {
            CheckMenuItem::with_id(
                app,
                format!("output:{}", o.id),
                &o.label,
                true,
                o.is_default,
                None::<&str>,
            )
        })
        .collect::<tauri::Result<_>>()?;
    let refs: Vec<&dyn tauri::menu::IsMenuItem<R>> = items
        .iter()
        .map(|i| i as &dyn tauri::menu::IsMenuItem<R>)
        .collect();
    let sound = Submenu::with_items(app, "Sound output", true, &refs)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open, &sep, &sound, &sep2, &quit])
}

/// Makes an output the default through the service, from the tray menu.
fn make_default(id: String) {
    tauri::async_runtime::spawn(async move {
        if let Ok(mut client) = crate::client().await {
            let _: Result<serde_json::Value, _> = client
                .call(
                    "audio.set",
                    json!({ "id": id, "value": AudioValue::MakeDefault }),
                )
                .await;
        }
    });
}

pub fn install<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let menu = build_menu(app, &[])?;
    let mut builder = TrayIconBuilder::with_id(TRAY)
        .tooltip("AnyGear")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "quit" => app.exit(0),
            id => {
                if let Some(output) = id.strip_prefix("output:") {
                    make_default(output.to_string());
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    if let Some(window) = app.get_webview_window("main") {
        let w = window.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if CLOSE_TO_TRAY.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        });
    }
    Ok(())
}

#[tauri::command]
pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::SeqCst);
}

/// The app calls this whenever the list of outputs or the default changes.
#[tauri::command]
pub fn update_tray_outputs<R: Runtime>(
    app: AppHandle<R>,
    outputs: Vec<TrayOutput>,
) -> Result<(), String> {
    let menu = build_menu(&app, &outputs).map_err(|e| e.to_string())?;
    if let Some(tray) = app.tray_by_id(TRAY) {
        tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
