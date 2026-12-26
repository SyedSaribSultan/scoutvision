//! The C functions of the engine library, as described in docs/CONTRACT.md.
//! All but `probe`, `still`, `cover` and `preview` must be called on the main thread.

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::OnceLock;

use scoutvision_core::{Command, EngineOpen, Probe, Snapshot};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, WebviewWindow};

use crate::{log, player};

// The functions below come from the Swift library on a Mac, from this crate elsewhere, or from stub.rs.
#[cfg(all(not(target_os = "macos"), not(feature = "stub-engine")))]
use scoutvision_engine_mpv as _;

extern "C" {
    fn sv_attach(window: *mut c_void, on_event: extern "C" fn(*const c_char)) -> *mut c_char;
    fn sv_probe(path: *const c_char) -> *mut c_char;
    fn sv_still(path: *const c_char, seconds: f64, out_path: *const c_char) -> *mut c_char;
    fn sv_cover(path: *const c_char, duration: f64, out_path: *const c_char) -> *mut c_char;
    fn sv_preview(path: *const c_char, seconds: f64, out_path: *const c_char) -> *mut c_char;
    fn sv_open(json: *const c_char);
    fn sv_command(json: *const c_char);
    fn sv_snapshot() -> *mut c_char;
    fn sv_free(text: *mut c_char);
}

/// The engine's callback carries no context, so the app it belongs to is kept here.
static APP: OnceLock<AppHandle> = OnceLock::new();

extern "C" fn on_event(json: *const c_char) {
    let text = unsafe { CStr::from_ptr(json) }.to_string_lossy();
    match (APP.get(), serde_json::from_str(&text)) {
        (Some(app), Ok(event)) => player::on_engine_event(app, event),
        (_, Err(error)) => eprintln!("the engine sent an unknown event: {error}: {text}"),
        (None, _) => {}
    }
}

/// Puts the video view under the web view.
pub fn attach(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    APP.get_or_init(|| app.clone());
    #[cfg(target_os = "macos")]
    let window = window.ns_window().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let window = window.hwnd().map_err(|e| e.to_string())?.0;
    #[cfg(target_os = "linux")]
    let kept = window.gtk_window().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    let window = gtk::glib::object::ObjectType::as_ptr(&kept).cast();
    take(unsafe { sv_attach(window, on_event) }).map_or(Ok(()), Err)
}

/// Reads a film without playing it. Blocks, so it belongs on a worker thread.
pub fn probe(path: &str) -> Result<Probe, String> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Answer {
        Failed { error: String },
        Read(Probe),
    }
    let path = CString::new(path).map_err(|e| e.to_string())?;
    let text = take(unsafe { sv_probe(path.as_ptr()) }).ok_or("the engine did not answer")?;
    match serde_json::from_str(&text).map_err(|e| format!("the engine's answer was not understood: {e}"))? {
        Answer::Failed { error } => Err(error),
        Answer::Read(probe) => Ok(probe),
    }
}

/// Writes a small JPEG of the frame at that time. Blocks, so it belongs on a worker thread.
pub fn still(path: &str, seconds: f64, out_path: &str) -> Result<(), String> {
    let path = CString::new(path).map_err(|e| e.to_string())?;
    let out_path = CString::new(out_path).map_err(|e| e.to_string())?;
    take(unsafe { sv_still(path.as_ptr(), seconds, out_path.as_ptr()) }).map_or(Ok(()), Err)
}

/// Writes a small JPEG that stands for the whole film. Blocks like `still`.
pub fn cover(path: &str, duration: f64, out_path: &str) -> Result<(), String> {
    let path = CString::new(path).map_err(|e| e.to_string())?;
    let out_path = CString::new(out_path).map_err(|e| e.to_string())?;
    take(unsafe { sv_cover(path.as_ptr(), duration, out_path.as_ptr()) }).map_or(Ok(()), Err)
}

/// Writes a tiny JPEG for the timeline. Blocks like `still`, but shorter.
pub fn preview(path: &str, seconds: f64, out_path: &str) -> Result<(), String> {
    let path = CString::new(path).map_err(|e| e.to_string())?;
    let out_path = CString::new(out_path).map_err(|e| e.to_string())?;
    take(unsafe { sv_preview(path.as_ptr(), seconds, out_path.as_ptr()) }).map_or(Ok(()), Err)
}

pub fn open(film: &EngineOpen) {
    log::line("engine", "open", film);
    unsafe { sv_open(json(film).as_ptr()) };
}

pub fn command(command: &Command) {
    log::line("engine", "command", command);
    unsafe { sv_command(json(command).as_ptr()) };
}

pub fn snapshot() -> Option<Snapshot> {
    let text = take(unsafe { sv_snapshot() })?;
    serde_json::from_str(&text).inspect_err(|e| eprintln!("the engine's snapshot was not understood: {e}")).ok()
}

/// JSON escapes every zero byte, so it always fits a C text.
fn json(message: &impl Serialize) -> CString {
    CString::new(serde_json::to_string(message).expect("messages are plain data")).expect("no zero bytes")
}

/// Takes over a text the engine allocated.
fn take(text: *mut c_char) -> Option<String> {
    if text.is_null() {
        return None;
    }
    let owned = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
    unsafe { sv_free(text) };
    Some(owned)
}
