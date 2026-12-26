//! The small window: only the film, above the other apps, in the corner of the screen.
//! `window::Place` keeps the size and the place of the big one meanwhile, so that it comes back as it was.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::commands::Answer;
use crate::{log, window};

const WIDTH: f64 = 400.0;
/// Between the window and the edges of the screen.
const MARGIN: f64 = 16.0;
const SMALLEST: LogicalSize<f64> = LogicalSize::new(280.0, 150.0);

#[derive(Default)]
pub struct Small(AtomicBool);

pub fn is_on(app: &AppHandle) -> bool {
    app.state::<Small>().0.load(Relaxed)
}

/// `shape` is the film's width divided by its height.
#[tauri::command]
pub async fn small_window(app: AppHandle, on: bool, shape: f64) -> Answer<()> {
    if on == is_on(&app) {
        return Ok(());
    }
    let window = app.get_webview_window("main").ok_or("there is no window")?;
    let result = if on { enter(&app, &window, shape).await } else { leave(&app, &window).await };
    let result = result.map_err(|e| e.to_string());
    if let Ok(size) = window.inner_size().and_then(|size| Ok(size.to_logical::<u32>(window.scale_factor()?))) {
        log::line("answer", "small_window", &result.as_ref().map(|()| json!({ "width": size.width, "height": size.height })));
    }
    result
}

async fn enter(app: &AppHandle, window: &WebviewWindow, shape: f64) -> tauri::Result<()> {
    app.state::<Small>().0.store(true, Relaxed);
    let entered = shrink(window, shape).await;
    if entered.is_err() {
        leave(app, window).await?;
    }
    entered
}

async fn shrink(window: &WebviewWindow, shape: f64) -> tauri::Result<()> {
    if window.is_fullscreen()? {
        window.set_fullscreen(false)?;
        // macOS slides the window back first, and refuses another size until it is there.
        tokio::time::sleep(Duration::from_millis(if cfg!(target_os = "macos") { 1200 } else { 100 })).await;
    }
    if window.is_maximized()? {
        window.unmaximize()?;
    }
    window.set_min_size(Some(SMALLEST))?;
    let height = (WIDTH / if shape.is_finite() { shape.clamp(1.0, 2.7) } else { 16.0 / 9.0 }).round();
    if let Some(screen) = window.current_monitor()? {
        let (scale, area) = (screen.scale_factor(), screen.work_area());
        let size = LogicalSize::new(WIDTH, height).to_physical::<u32>(scale);
        let away = (MARGIN * scale) as i32;
        window.set_size(size)?;
        window.set_position(corner(area.position, area.size, size, away))?;
    }
    // A check must not stand in somebody's way.
    if !window::in_background() {
        window.set_always_on_top(true)?;
        window.set_visible_on_all_workspaces(true)?;
    }
    Ok(())
}

fn corner(at: PhysicalPosition<i32>, area: PhysicalSize<u32>, size: PhysicalSize<u32>, away: i32) -> PhysicalPosition<i32> {
    let far = |start: i32, whole: u32, part: u32| start + whole as i32 - part as i32 - away;
    PhysicalPosition::new(far(at.x, area.width, size.width), far(at.y, area.height, size.height))
}

async fn leave(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    window.set_always_on_top(false)?;
    window.set_visible_on_all_workspaces(false)?;
    let config = &app.config().app.windows[0];
    let least = config.min_width.zip(config.min_height).map(|(width, height)| LogicalSize::new(width, height));
    window.set_min_size(least)?;
    let (done, is_back) = tokio::sync::oneshot::channel();
    let (handle, main) = (app.clone(), window.clone());
    window.run_on_main_thread(move || {
        if let Err(error) = window::put_back(&handle, &main) {
            eprintln!("the window did not get its size back: {error}");
        }
        handle.state::<Small>().0.store(false, Relaxed);
        let _ = done.send(());
    })?;
    let _ = is_back.await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sits_in_the_lower_right_corner() {
        // The second screen, left of the first, with a taskbar.
        let at = corner(PhysicalPosition::new(-1920, 0), PhysicalSize::new(1920, 1040), PhysicalSize::new(400, 225), 16);
        assert_eq!((at.x, at.y), (-416, 799));
    }
}
