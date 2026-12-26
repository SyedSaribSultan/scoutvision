//! The player engine for Windows and Linux: libmpv behind the C functions of docs/CONTRACT.md.
//!
//! It also builds on a Mac, where it plays without a picture. That is for checks: see tests/play.rs.

mod cues;
#[cfg(target_os = "linux")]
mod desktop;
mod facts;
mod mpv;
mod player;
mod still;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "headless.rs")]
mod system;

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use player::Player;
use scoutvision_core::{Command, EngineOpen};

type OnEvent = extern "C" fn(*const c_char);

static PLAYER: Mutex<Option<(OnEvent, Player)>> = Mutex::new(None);
/// Whether the main thread already knows that mpv has something to say.
static IS_CALLED: AtomicBool = AtomicBool::new(false);

/// mpv calls this from any thread, many times a second.
extern "C" fn wake(_: *mut c_void) {
    if !IS_CALLED.swap(true, Ordering::AcqRel) {
        system::call_main_thread();
    }
}

/// The answer to `wake`, on the main thread.
fn listen() {
    IS_CALLED.store(false, Ordering::Release);
    with_player(Player::listen);
}

/// Works with the player, then sends its events. The lock is free again by then, as an event may lead to a call.
fn with_player(work: impl FnOnce(&mut Player)) {
    let (on_event, events) = {
        let mut player = PLAYER.lock().unwrap();
        let Some((on_event, player)) = player.as_mut() else { return };
        work(player);
        #[cfg(target_os = "linux")]
        desktop::show(player.showing());
        (*on_event, std::mem::take(&mut player.out))
    };
    for event in events {
        on_event(json(&event).as_ptr());
    }
}

/// A press in the desktop's media panel.
#[cfg(target_os = "linux")]
fn media_key(word: &str) {
    with_player(|player| player.key(word));
}

#[cfg(target_os = "linux")]
fn position() -> Option<f64> {
    PLAYER.lock().unwrap().as_ref().map(|(_, player)| player.snapshot().position)
}

/// Puts the picture under the web page of that window. Returns null, or an error text.
///
/// # Safety
/// `window` is the window's own handle, on Linux its GtkWindow, and this is its thread.
#[no_mangle]
pub unsafe extern "C" fn sv_attach(window: *mut c_void, on_event: OnEvent) -> *mut c_char {
    let mut kept = PLAYER.lock().unwrap();
    if kept.is_some() {
        return std::ptr::null_mut();
    }
    let made = system::prepare(window).and_then(|options| {
        let mut options: Vec<_> = options.iter().map(|(name, value)| (*name, value.as_str())).collect();
        // Checks run silent.
        if std::env::var("SV_MUTE").is_ok_and(|value| !value.is_empty() && value != "0") {
            options.push(("ao", "null"));
        }
        let player = Player::new(&options)?;
        #[cfg(target_os = "linux")]
        system::begin(player.mpv())?;
        Ok(player)
    });
    match made {
        Ok(player) => {
            player.mpv().on_wakeup(wake);
            *kept = Some((on_event, player));
            std::ptr::null_mut()
        }
        Err(error) => give(&error),
    }
}

/// # Safety
/// Texts are valid C texts. The same goes for every function below.
#[no_mangle]
pub unsafe extern "C" fn sv_probe(path: *const c_char) -> *mut c_char {
    match facts::read(&read(path)) {
        Ok(facts) => json(&facts.probe).into_raw(),
        Err(error) => json(&serde_json::json!({ "error": error })).into_raw(),
    }
}

/// # Safety
/// See `sv_probe`.
#[no_mangle]
pub unsafe extern "C" fn sv_still(path: *const c_char, seconds: f64, out_path: *const c_char) -> *mut c_char {
    still::write(&read(path), seconds, &read(out_path)).map_or_else(|error| give(&error), |()| std::ptr::null_mut())
}

/// # Safety
/// See `sv_probe`.
#[no_mangle]
pub unsafe extern "C" fn sv_cover(path: *const c_char, duration: f64, out_path: *const c_char) -> *mut c_char {
    still::write_cover(&read(path), duration, &read(out_path)).map_or_else(|error| give(&error), |()| std::ptr::null_mut())
}

/// A still is made quickly enough here to serve as a picture on the timeline too.
///
/// # Safety
/// See `sv_probe`.
#[no_mangle]
pub unsafe extern "C" fn sv_preview(path: *const c_char, seconds: f64, out_path: *const c_char) -> *mut c_char {
    sv_still(path, seconds, out_path)
}

/// # Safety
/// See `sv_probe`.
#[no_mangle]
pub unsafe extern "C" fn sv_open(text: *const c_char) {
    match serde_json::from_str::<EngineOpen>(&read(text)) {
        Ok(film) => with_player(|player| player.open(film)),
        Err(error) => eprintln!("the open message was not understood: {error}"),
    }
}

/// # Safety
/// See `sv_probe`.
#[no_mangle]
pub unsafe extern "C" fn sv_command(text: *const c_char) {
    match serde_json::from_str::<Command>(&read(text)) {
        Ok(command) => with_player(|player| player.command(command)),
        Err(error) => eprintln!("a command was not understood: {error}"),
    }
}

#[no_mangle]
pub extern "C" fn sv_snapshot() -> *mut c_char {
    PLAYER.lock().unwrap().as_ref().map_or(std::ptr::null_mut(), |(_, player)| json(&player.snapshot()).into_raw())
}

/// # Safety
/// `text` came from one of the functions above, and is freed once.
#[no_mangle]
pub unsafe extern "C" fn sv_free(text: *mut c_char) {
    if !text.is_null() {
        drop(CString::from_raw(text));
    }
}

unsafe fn read(text: *const c_char) -> String {
    CStr::from_ptr(text).to_string_lossy().into_owned()
}

fn give(text: &str) -> *mut c_char {
    CString::new(text.replace('\0', "")).expect("no zero bytes are left").into_raw()
}

/// JSON escapes every zero byte, so it always fits a C text.
fn json(message: &impl serde::Serialize) -> CString {
    CString::new(serde_json::to_string(message).expect("messages are plain data")).expect("no zero bytes")
}
