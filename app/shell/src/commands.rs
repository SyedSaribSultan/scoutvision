//! The Tauri commands of docs/CONTRACT.md. The ones without `async` run on the main thread.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use scoutvision_core::{Command, Library, Neighbours, RecentFilm, Settings, SettingsPatch, Snapshot, View};
use serde::Serialize;
use tauri::ipc::{Invoke, InvokeBody, Response};
use tauri::{AppHandle, Manager, Wry};

use crate::details;
use crate::engine;
use crate::library;
use crate::log;
use crate::player::{self, Player};
use crate::together;
use crate::words;

pub fn handler() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    let commands: fn(Invoke<Wry>) -> bool = tauri::generate_handler![
        open_film, player, snapshot, recent, forget, neighbours, library, add_folder, take_off_folder, show_folder, open_privacy_settings, get_settings, set_settings, pick_film, pick_subtitle,
        together::sharing, together::party_open, together::party_join, together::party_choose, together::party_admit, together::party_start, together::party_say, together::party_film,
        together::party_leave, together::arriving_open, together::arriving_quality, together::arriving_pause, together::arriving_keep, together::arriving_remove, together::sending_pause, together::sending_stop,
        together::copied_invite, together::copied_link, together::link_look, together::link_file, together::link_take, together::link_drop, together::close_now, together::close_when_sent,
        words::find_subtitles, words::take_subtitle, words::open_subtitle_key, words::open_subtitle_source,
        details::film_page, details::film_details, details::details_search, details::details_choose, details::details_source, details::details_has_key, details::details_set_key,
        crate::small::small_window, window_buttons, preview, fonts, set_off_list, mark_watched, history, clear_history, show_film
    ];
    move |invoke| {
        if let InvokeBody::Json(args) = invoke.message.payload() {
            log::line("command", invoke.message.command(), args);
        }
        commands(invoke)
    }
}

/// Every answer is a value or a text fit to show.
pub type Answer<T> = Result<T, String>;

fn answer<T: Serialize>(name: &str, result: scoutvision_core::Result<T>) -> Answer<T> {
    let result = result.map_err(|e| e.to_string());
    log::line("answer", name, &result);
    result
}

#[tauri::command]
async fn open_film(app: AppHandle, path: PathBuf, from_start: Option<bool>) -> Answer<()> {
    let result = player::open(&app, path, from_start.unwrap_or(false).then_some(0.0)).await;
    log::line("answer", "open_film", &result);
    result
}

#[tauri::command]
fn player(app: AppHandle, command: Command) {
    player::command(&app, command);
}

#[tauri::command]
fn snapshot(app: AppHandle) -> Snapshot {
    let snapshot = player::snapshot(&app);
    log::line("answer", "snapshot", &snapshot);
    snapshot
}

#[tauri::command]
async fn recent(app: AppHandle) -> Answer<Vec<RecentFilm>> {
    // The interface asks right after a film stops, while its still is being made.
    let recent = tauri::async_runtime::spawn_blocking(move || {
        let player = app.state::<Player>();
        player.stills.wait();
        let recent = player.store().recent();
        recent
    });
    answer("recent", recent.await.map_err(|e| e.to_string())?)
}

#[tauri::command]
async fn forget(app: AppHandle, id: String) -> Answer<()> {
    answer("forget", app.state::<Player>().store().forget(&id))
}

/// Takes a film off the recent list, or puts it back.
#[tauri::command]
async fn set_off_list(app: AppHandle, id: String, off: bool) -> Answer<()> {
    answer("set_off_list", app.state::<Player>().store().set_off_list(&id, off))
}

#[tauri::command]
async fn mark_watched(app: AppHandle, path: PathBuf, watched: bool) -> Answer<()> {
    let result = tauri::async_runtime::spawn_blocking(move || library::mark(&app, &path, watched)).await;
    let result = result.map_err(|e| e.to_string())?;
    log::line("answer", "mark_watched", &result);
    result
}

#[tauri::command]
async fn history(app: AppHandle) -> Answer<Vec<View>> {
    answer("history", app.state::<Player>().store().history())
}

#[tauri::command]
async fn clear_history(app: AppHandle) -> Answer<()> {
    answer("clear_history", app.state::<Player>().store().clear_history())
}

/// A tiny JPEG of the open film at that time, as bytes.
#[tauri::command]
async fn preview(app: AppHandle, seconds: f64) -> Answer<Response> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let film = app.state::<Player>().film().filter(|film| !player::is_arriving(film)).ok_or("no pictures of this film yet")?;
    let made = tauri::async_runtime::spawn_blocking(move || {
        let file = std::env::temp_dir().join(format!("scoutvision-{}-{}.jpg", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        engine::preview(&film.path, seconds, &file.to_string_lossy())?;
        let bytes = std::fs::read(&file).map_err(|e| e.to_string());
        let _ = std::fs::remove_file(&file);
        bytes
    });
    let bytes = made.await.map_err(|e| e.to_string())?;
    log::line("answer", "preview", bytes.as_ref().map(Vec::len));
    bytes.map(Response::new)
}

/// The names of the fonts on this computer, in order.
#[tauri::command]
async fn fonts() -> Answer<Vec<String>> {
    let read = tauri::async_runtime::spawn_blocking(|| {
        let mut fonts = fontdb::Database::new();
        fonts.load_system_fonts();
        let names = fonts.faces().filter_map(|face| face.families.first().map(|(name, _)| name.clone()));
        // The system hides its own fonts behind a dot.
        names.filter(|name| !name.starts_with('.')).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
    });
    let names: Vec<String> = read.await.map_err(|e| e.to_string())?;
    answer("fonts", Ok(names))
}

/// Shows a film of the library in the system's file manager.
#[tauri::command]
fn show_film(app: AppHandle, path: PathBuf) -> Answer<()> {
    let result = library::show_film(&app, &path);
    log::line("answer", "show_film", &result);
    result
}

#[tauri::command]
async fn neighbours(app: AppHandle) -> Answer<Neighbours> {
    let path = app.state::<Player>().film().map(|film| film.path);
    let found = path.map_or(Neighbours { previous: None, next: None }, scoutvision_core::neighbours);
    let keys = Command::MediaKeys { previous: found.previous.is_some(), next: found.next.is_some() };
    app.run_on_main_thread(move || engine::command(&keys)).map_err(|e| e.to_string())?;
    answer("neighbours", Ok(found))
}

#[tauri::command]
async fn library(app: AppHandle) -> Answer<Library> {
    let read = tauri::async_runtime::spawn_blocking(move || {
        let library = library::read(&app);
        details::take_in(&app, &library);
        library
    });
    answer("library", Ok(read.await.map_err(|e| e.to_string())?))
}

/// Adds a folder to the library. The interface leaves the path out, and the viewer picks one.
#[tauri::command]
async fn add_folder(app: AppHandle, path: Option<PathBuf>) -> Answer<()> {
    let result = library::add(&app, path).await;
    log::line("answer", "add_folder", &result);
    result
}

#[tauri::command]
async fn take_off_folder(app: AppHandle, path: PathBuf) -> Answer<()> {
    let result = library::take_off(&app, &path);
    log::line("answer", "take_off_folder", &result);
    result
}

/// Opens a folder of the library in the file manager, or the library itself.
#[tauri::command]
fn show_folder(app: AppHandle, path: Option<PathBuf>) -> Answer<()> {
    library::show(&app, path)
}

#[tauri::command]
fn open_privacy_settings() -> Answer<()> {
    // The interface offers this on a Mac only. Windows has no such setting.
    library::open_with_system("x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders")
}

#[tauri::command]
async fn get_settings(app: AppHandle) -> Answer<Settings> {
    let player = app.state::<Player>();
    player.keep_volume();
    let settings = player.store().settings();
    answer("get_settings", settings)
}

#[tauri::command]
async fn set_settings(app: AppHandle, patch: SettingsPatch) -> Answer<Settings> {
    let player = app.state::<Player>();
    player.keep_volume();
    let settings = player.store().set_settings(&patch);
    if let (true, Ok(settings)) = (patch.clear_voices.is_some() || patch.night_sound.is_some(), &settings) {
        let shape = Command::ShapeSound { clear_voices: settings.clear_voices, night_sound: settings.night_sound };
        app.run_on_main_thread(move || engine::command(&shape)).map_err(|e| e.to_string())?;
    }
    answer("set_settings", settings)
}

#[tauri::command]
async fn pick_film(app: AppHandle) -> Answer<()> {
    player::pick_film(&app).await
}

#[tauri::command]
async fn pick_subtitle(app: AppHandle) {
    player::pick_subtitle(&app).await
}

/// Close, minimise and zoom leave the picture together with the interface's own controls.
#[tauri::command]
fn window_buttons(window: tauri::WebviewWindow, shown: bool) {
    crate::window::show_buttons(&window, shown);
}
