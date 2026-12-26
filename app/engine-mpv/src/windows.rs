//! The window mpv draws into: a black child of the app's window that lies under the web page.
//!
//! The app's window itself stays solid black and only the page is see-through. So the desktop never shows,
//! also not before the first frame or while the window grows faster than the picture.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, PostMessageW, RegisterClassExW, SetWindowPos, HWND_BOTTOM, SIZE_MINIMIZED, SWP_NOACTIVATE,
    WM_APP, WM_SIZE, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_VISIBLE,
};

/// "mpv has something to say."
const LISTEN: u32 = WM_APP + 1;

static STAGE: AtomicIsize = AtomicIsize::new(0);

fn stage() -> HWND {
    STAGE.load(Ordering::Acquire) as HWND
}

pub fn prepare(window: *mut c_void) -> Result<Vec<(&'static str, String)>, String> {
    if window.is_null() {
        return Err("There is no window to draw into.".into());
    }
    let window: HWND = window.cast();
    let class: Vec<u16> = "ScoutVisionStage\0".encode_utf16().collect();
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let description = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(on_message),
            hInstance: module,
            hbrBackground: GetStockObject(BLACK_BRUSH),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&description);
        // Without WS_CLIPSIBLINGS: with it Windows cuts away all that lies under the page, though the page is see-through.
        let style = WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN;
        let stage = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), style, 0, 0, 1, 1, window, std::ptr::null_mut(), module, std::ptr::null());
        if stage.is_null() {
            return Err(format!("No place for the picture could be made: {}", std::io::Error::last_os_error()));
        }
        STAGE.store(stage as isize, Ordering::Release);
        fit(window);
        SetWindowSubclass(window, Some(on_window_message), 1, 0);
        // The lower half only. mpv would take a number filled up with ones for no window at all.
        let number = stage as usize as u32;
        Ok(vec![
            ("wid", number.to_string()),
            ("vo", "gpu-next".into()),
            ("gpu-api", "d3d11".into()),
            // Windows' own media panel and the media keys.
            ("media-controls", "yes".into()),
            ("input-media-keys", "yes".into()),
        ])
    }
}

/// Fills the window, at the very back.
unsafe fn fit(window: HWND) {
    let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if GetClientRect(window, &mut area) != 0 && area.right > 0 && area.bottom > 0 {
        SetWindowPos(stage(), HWND_BOTTOM, 0, 0, area.right, area.bottom, SWP_NOACTIVATE);
    }
}

unsafe extern "system" fn on_window_message(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if message == WM_SIZE && w != SIZE_MINIMIZED as usize {
        fit(window);
    }
    DefSubclassProc(window, message, w, l)
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == LISTEN {
        crate::listen();
        return 0;
    }
    DefWindowProcW(window, message, w, l)
}

pub fn call_main_thread() {
    unsafe { PostMessageW(stage(), LISTEN, 0, 0) };
}
