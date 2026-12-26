//! The window: black, with the traffic lights over the film. It opens where it was left.

use std::path::PathBuf;
use std::sync::Mutex;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSWindow, NSWindowAnimationBehavior, NSWindowButton, NSWindowStyleMask};
use objc2_foundation::NSString;
use objc2_quartz_core::CATransaction;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};

/// SV_BACKGROUND=1, for checks: open behind the other windows and never take the keyboard.
pub fn in_background() -> bool {
    std::env::var_os("SV_BACKGROUND").is_some()
}

/// The window's size and place as macOS itself writes them, so that it also sorts out
/// a screen that is no longer there.
pub struct Place {
    file: PathBuf,
    frame: Mutex<Option<String>>,
}

impl Place {
    pub fn new(file: PathBuf) -> Self {
        let frame = std::fs::read_to_string(&file).ok();
        Self { file, frame: Mutex::new(frame) }
    }

    pub fn save(&self) {
        if let Some(frame) = &*self.frame.lock().unwrap() {
            if let Err(error) = std::fs::write(&self.file, frame) {
                eprintln!("the window's place was not saved: {error}");
            }
        }
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
    if let Some(main) = MainThreadMarker::new() {
        // Otherwise macOS adds tab items to the View menu.
        NSWindow::setAllowsAutomaticWindowTabbing(false, main);
    }
    put_back(app, &window)?;
    Ok(window)
}

/// To where it was left.
pub fn put_back(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let frame = app.state::<Place>().frame.lock().unwrap().clone();
    if let Some(frame) = frame {
        native(window)?.setFrameFromString(&NSString::from_str(&frame));
    }
    Ok(())
}

pub fn show(window: &WebviewWindow) -> tauri::Result<()> {
    if in_background() {
        native(window)?.orderBack(None);
        return Ok(());
    }
    window.show()?;
    window.set_focus()
}

pub fn hide(app: &AppHandle) {
    // Tauri's own hide waits for the main thread to be free, which is after everything that quitting does.
    if let Some(window) = app.get_webview_window("main") {
        let _ = native(&window).map(|native| {
            native.setAnimationBehavior(NSWindowAnimationBehavior::None);
            native.orderOut(None);
        });
    }
    // And macOS keeps the change to itself until then, unless told.
    CATransaction::flush();
}

pub fn show_buttons(window: &WebviewWindow, shown: bool) {
    let Ok(native) = native(window) else { return };
    for button in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
        if let Some(button) = native.standardWindowButton(button) {
            button.setHidden(!shown);
        }
    }
}

/// Notes the new size or place. A fullscreen window has neither.
pub fn moved(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    let Ok(native) = native(&window) else { return };
    // While the window grows to fullscreen it is not marked as such yet, but already covers the screen.
    let covers_screen = native.screen().is_some_and(|screen| screen.frame() == native.frame());
    if native.isVisible() && !covers_screen && !native.styleMask().contains(NSWindowStyleMask::FullScreen) {
        *app.state::<Place>().frame.lock().unwrap() = Some(native.stringWithSavedFrame().to_string());
    }
}

fn native(window: &WebviewWindow) -> tauri::Result<&NSWindow> {
    // Safe: the pointer is the live window behind `window`, and every caller is on the main thread.
    window.ns_window().map(|pointer| unsafe { &*pointer.cast::<NSWindow>() })
}
