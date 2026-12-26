//! The window on Windows and Linux: black, without the system's frame. The page draws the three buttons itself
//! (WindowButtons.tsx). It opens where it was left. The same functions as in window_mac.rs.

#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::window::Color;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder};

/// SV_BACKGROUND=1, for checks: never take the keyboard.
pub fn in_background() -> bool {
    std::env::var_os("SV_BACKGROUND").is_some()
}

/// Before anything of GTK is used.
#[cfg(target_os = "linux")]
pub fn choose_screen() {
    // Wayland does not let a window say where it stands, or stay above others. The small window needs both, and every
    // Wayland desktop also shows X11 windows. Where that is missing, Wayland has to do.
    gtk::gdk::set_allowed_backends("x11,wayland");
    // With NVIDIA's own driver the page stays white when it is handed over on the graphics chip.
    if Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // Safe: this is the first thing the app does, on its only thread.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
}

#[derive(Clone, Copy)]
struct Frame {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    is_maximized: bool,
}

impl Frame {
    /// Five numbers with spaces between them.
    fn read(text: &str) -> Option<Self> {
        let numbers: Vec<i64> = text.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
        let [x, y, width, height, is_maximized] = numbers[..] else { return None };
        Some(Self { x: x.try_into().ok()?, y: y.try_into().ok()?, width: width.try_into().ok()?, height: height.try_into().ok()?, is_maximized: is_maximized != 0 })
    }

    fn write(&self) -> String {
        format!("{} {} {} {} {}", self.x, self.y, self.width, self.height, u8::from(self.is_maximized))
    }
}

/// The window's size and place. While it is maximised, those it goes back to.
pub struct Place {
    file: PathBuf,
    frame: Mutex<Option<Frame>>,
}

impl Place {
    pub fn new(file: PathBuf) -> Self {
        let frame = std::fs::read_to_string(&file).ok().and_then(|text| Frame::read(&text));
        Self { file, frame: Mutex::new(frame) }
    }

    pub fn save(&self) {
        if let Some(frame) = *self.frame.lock().unwrap() {
            if let Err(error) = std::fs::write(&self.file, frame.write()) {
                eprintln!("the window's place was not saved: {error}");
            }
        }
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
        .decorations(false)
        // Nothing for the page, so that the film shows through it. The window itself has no such thing and is black.
        .background_color(Color(0, 0, 0, 0))
        .build()?;
    put_back(app, &window)?;
    Ok(window)
}

/// To where it was left.
pub fn put_back(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let frame = *app.state::<Place>().frame.lock().unwrap();
    if let Some(frame) = frame {
        // A screen may be gone since. The top of the window has to be within reach.
        let is_there = |monitor: &tauri::Monitor| {
            let (at, size) = (monitor.position(), monitor.size());
            let middle = frame.x + frame.width as i32 / 2;
            (at.x..at.x + size.width as i32).contains(&middle) && (at.y - 8..at.y + size.height as i32 - 40).contains(&frame.y)
        };
        if window.available_monitors()?.iter().any(is_there) {
            window.set_position(PhysicalPosition::new(frame.x, frame.y))?;
            window.set_size(PhysicalSize::new(frame.width, frame.height))?;
        }
        if frame.is_maximized {
            window.maximize()?;
        }
    }
    Ok(())
}

pub fn show(window: &WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    if in_background() { Ok(()) } else { window.set_focus() }
}

/// The page draws them, and hides them itself.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

pub fn show_buttons(_window: &WebviewWindow, _shown: bool) {}

/// Notes the new size or place. A fullscreen or minimised window has neither.
pub fn moved(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    let is = |answer: tauri::Result<bool>| answer.unwrap_or(false);
    if !is(window.is_visible()) || is(window.is_minimized()) || is(window.is_fullscreen()) {
        return;
    }
    let place = app.state::<Place>();
    let mut kept = place.frame.lock().unwrap();
    if is(window.is_maximized()) {
        if let Some(frame) = kept.as_mut() {
            frame.is_maximized = true;
        }
        return;
    }
    if let (Ok(at), Ok(size)) = (window.outer_position(), window.inner_size()) {
        *kept = Some(Frame { x: at.x, y: at.y, width: size.width, height: size.height, is_maximized: false });
    }
}
