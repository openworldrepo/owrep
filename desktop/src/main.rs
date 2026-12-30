#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The window of the owrep app. Everything it can do is in `owrep::app`.

use owrep::app::shortcut::{set_launcher, Launcher};
use owrep::app::{Answer, App};
use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

/// Runs work that takes time off the thread that draws the window.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> Answer<T> + Send + 'static) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(work).await.unwrap_or(Err("failed"))
}

#[tauri::command]
async fn call(app: State<'_, &'static App>, command: String, args: Value, on: Channel<u64>) -> Answer<Value> {
    let app = *app;
    aside(move || {
        app.call(&command, args, &|done| {
            let _ = on.send(done);
        })
    })
    .await
}

/// Converts a text and saves it where the reader chooses. `false` if no place was chosen.
#[tauri::command]
async fn export(
    window: AppHandle,
    app: State<'_, &'static App>,
    args: Value,
    on: Channel<u64>,
) -> Answer<bool> {
    let app = *app;
    aside(move || {
        let (name, data) = app.export(args, &|done| {
            let _ = on.send(done);
        })?;
        let extension = name.rsplit('.').next().unwrap_or_default().to_owned();
        let dialog = window.dialog().file().set_file_name(name).add_filter(&extension, &[&extension]);
        let Some(target) = dialog.blocking_save_file() else { return Ok(false) };
        let target = target.into_path().map_err(|_| "unwritable")?;
        std::fs::write(target, data).map(|()| true).map_err(|_| "unwritable")
    })
    .await
}

/// What a shortcut starts. Installers put the app in the menu themselves; an AppImage does not.
fn launcher() -> Option<Launcher> {
    let image = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from);
    let in_menu = image.is_none();
    Some(Launcher { program: image.or_else(|| std::env::current_exe().ok())?, args: Vec::new(), in_menu })
}

fn main() {
    if let Some(launcher) = launcher() {
        set_launcher(launcher);
    }
    let app: &'static App = Box::leak(Box::new(App::of_this_computer().expect("the catalog can be opened")));
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // The window opens as large as the screen, and after that as it was left.
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(app)
        .invoke_handler(tauri::generate_handler![call, export])
        .run(tauri::generate_context!())
        .expect("the window can be opened");
}
