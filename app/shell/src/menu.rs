//! The menu bar. The Playback items carry no shortcuts: a menu shortcut would take the key away
//! from the interface, which handles Space, the arrows and the rest itself.

use tauri::menu::{AboutMetadata, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Wry};

use crate::player;
use scoutvision_core::{Command, Snapshot};

const SKIP: f64 = 10.0;

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let about = AboutMetadata { version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() };
    let scoutvision = SubmenuBuilder::new(app, "ScoutVision")
        .about(Some(about))
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    let open = MenuItemBuilder::with_id("open", "Open...").accelerator("Cmd+O").build(app)?;
    let file = SubmenuBuilder::new(app, "File").item(&open).separator().close_window().build()?;
    let playback = SubmenuBuilder::new(app, "Playback")
        .text("toggle", "Play or Pause")
        .separator()
        .text("forward", "Skip Forward 10 Seconds")
        .text("back", "Skip Back 10 Seconds")
        .build()?;
    let view = SubmenuBuilder::new(app, "View").fullscreen().build()?;
    let window = SubmenuBuilder::with_id(app, WINDOW_SUBMENU_ID, "Window").minimize().maximize().build()?;
    MenuBuilder::new(app).items(&[&scoutvision, &file, &playback, &view, &window]).build()
}

pub fn chosen(app: &AppHandle, id: &str) {
    match id {
        "open" => {
            let app = app.clone();
            // A failure reaches the interface as an event.
            tauri::async_runtime::spawn(async move { player::pick_film(&app).await });
        }
        "toggle" => player::command(app, Command::Toggle),
        "forward" => skip(app, SKIP),
        "back" => skip(app, -SKIP),
        _ => {}
    }
}

fn skip(app: &AppHandle, seconds: f64) {
    let Snapshot { film: Some(_), position, duration, .. } = player::snapshot(app) else { return };
    let position = (position + seconds).clamp(0.0, duration.max(0.0));
    player::command(app, Command::Seek { position, exact: true });
}
