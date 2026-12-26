//! Without a window, for checks on a Mac: the film plays, but nothing is drawn.

use std::ffi::c_void;

extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

pub fn prepare(_window: *mut c_void) -> Result<Vec<(&'static str, String)>, String> {
    Ok(vec![("vo", "null".into())])
}

extern "C" fn answer(_: *mut c_void) {
    crate::listen();
}

pub fn call_main_thread() {
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), answer) };
}
