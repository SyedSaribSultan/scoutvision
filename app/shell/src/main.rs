//! ScoutVision's shell: one window, the engine under it, files, commands and events.
//! docs/CONTRACT.md describes every message that passes through here.

// Without this Windows opens a console beside the window. A check that reads the log still gets it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod awake;
mod commands;
mod details;
mod engine;
mod library;
mod log;
#[cfg(target_os = "macos")]
mod menu;
mod player;
mod small;
mod stills;
mod together;
mod words;
#[cfg(feature = "stub-engine")]
mod stub;
#[cfg_attr(target_os = "macos", path = "window_mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "window_frameless.rs")]
mod window;

use std::path::{Path, PathBuf};

use scoutvision_core::Store;
use tauri::{Manager, RunEvent, WindowEvent};

/// Where the saved places and settings live. SV_DATA points checks somewhere else.
fn data_folder() -> PathBuf {
    std::env::var_os("SV_DATA").map(PathBuf::from).unwrap_or_else(|| {
        if cfg!(windows) {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("ScoutVision")
        } else if cfg!(target_os = "linux") {
            let shared = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
            shared.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".local/share")).join("scoutvision")
        } else {
            std::env::home_dir().unwrap_or_default().join("Library/Application Support/ScoutVision")
        }
    })
}

/// A film given on the command line.
fn film_argument() -> Option<PathBuf> {
    let path = std::env::args_os().nth(1).filter(|text| !text.to_string_lossy().starts_with('-'))?;
    std::path::absolute(path).ok()
}

/// On Windows and Linux a film opened from its folder starts the app once more. That one hands the film to the first and ends.
#[cfg(not(target_os = "macos"))]
fn only_once(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    // Checks run beside the app someone has open.
    if std::env::var_os("SV_DATA").is_some() {
        return builder;
    }
    builder.plugin(tauri_plugin_single_instance::init(|app, args, folder| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        if let Some(film) = args.get(1).filter(|text| !text.starts_with('-')) {
            player::open_unasked(app, Path::new(&folder).join(film));
        }
    }))
}

/// Without its engine or its window there is no app. Outside a Mac nobody would see why.
#[cfg(not(target_os = "macos"))]
fn explain(error: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("ScoutVision could not start").set_description(error).show();
}

/// The app also starts when nothing can be kept, for example on a full disk.
fn open_store(data: &Path) -> Store {
    Store::open(data.join("scoutvision.db")).unwrap_or_else(|error| {
        eprintln!("nothing will be remembered this time: {error}");
        // This store lives in memory, but still looks for stills in the current folder. There are none in "/".
        let _ = std::env::set_current_dir("/");
        Store::open(":memory:").expect("a store in memory needs no disk")
    })
}

fn main() {
    #[cfg(target_os = "linux")]
    window::choose_screen();
    let data = data_folder();
    let film = film_argument();
    let store = open_store(&data);
    let pictures = [data.join("stills"), data.join("covers")];

    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder
        .activate_ignoring_other_apps(!window::in_background())
        .menu(menu::build)
        .on_menu_event(|app, event| menu::chosen(app, event.id().as_ref()));
    #[cfg(not(target_os = "macos"))]
    let builder = only_once(builder);

    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut app = builder
        .manage(player::Player::new(store))
        .manage(words::Words::new(&data))
        .manage(window::Place::new(data.join("window.txt")))
        .manage(small::Small::default())
        .invoke_handler(commands::handler())
        .setup(move |app| {
            let handle = app.handle();
            // The only folders the page may load pictures from.
            for folder in &pictures {
                handle.asset_protocol_scope().allow_directory(folder, false)?;
            }
            library::start(handle)?;
            details::start(handle, &data);
            together::start(handle, &data);
            let window = window::create(handle)?;
            #[cfg(not(target_os = "macos"))]
            engine::attach(handle, &window).inspect_err(|error| explain(error))?;
            #[cfg(target_os = "macos")]
            engine::attach(handle, &window)?;
            window::show(&window)?;
            log::listen(handle);
            // Finder's files arrive before the window exists, so one may already be waiting.
            let waiting = handle.state::<player::Player>().start();
            if let Some(path) = waiting.or(film) {
                player::open_unasked(handle, path);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("ScoutVision could not start");

    #[cfg(target_os = "macos")]
    if window::in_background() {
        app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }

    app.run(|app, event| match event {
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => {
            if let Some(path) = urls.iter().find_map(|url| url.to_file_path().ok()) {
                player::open_unasked(app, path);
            }
        }
        RunEvent::WindowEvent { event: WindowEvent::Moved(_) | WindowEvent::Resized(_), .. } if !small::is_on(app) => window::moved(app),
        RunEvent::WindowEvent { event: WindowEvent::CloseRequested { api, .. }, .. } => {
            if together::holds_open(app) {
                api.prevent_close();
            } else {
                window::hide(app);
                player::leave(app);
            }
        }
        // Reached by closing the window and by Cmd+Q alike. mpv is not asked to end: it goes with the app.
        // Waiting for it here, on the thread its window lives on, could take for ever.
        // The window goes first: what is left to do takes a moment, and nobody should have to watch it.
        RunEvent::Exit => {
            window::hide(app);
            player::leave(app);
            app.state::<window::Place>().save();
            std::thread::scope(|both| {
                both.spawn(|| together::stop(app));
                app.state::<player::Player>().stills.wait();
            });
        }
        _ => {}
    });
}
