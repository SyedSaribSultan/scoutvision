//! The place the picture goes on Linux: a surface for OpenGL that lies under the web page, in the same window.
//!
//! X11 and Wayland both lack what Windows has, a window of its own for the film under a page one can see through.
//! So mpv does not open one. It paints into this surface whenever GTK draws the window, and GTK lays the page over it.

use std::cell::OnceCell;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};

use gtk::prelude::*;
use gtk::glib;
use libloading::Library;

use crate::mpv::{self, error_text, functions, Mpv};

// render.h and render_gl.h of mpv (ISC licence).

type Raw = *mut c_void;

functions! {
    Painter;
    mpv_render_context_create: fn(*mut Raw, Raw, *mut Param) -> c_int;
    mpv_render_context_set_update_callback: fn(Raw, Option<extern "C" fn(Raw)>, Raw);
    mpv_render_context_update: fn(Raw) -> u64;
    mpv_render_context_render: fn(Raw, *mut Param) -> c_int;
}

#[repr(C)]
struct Param {
    kind: c_int,
    data: Raw,
}
#[repr(C)]
struct GlInit {
    address: extern "C" fn(Raw, *const c_char) -> Raw,
    context: Raw,
}
#[repr(C)]
struct GlTarget {
    buffer: c_int,
    width: c_int,
    height: c_int,
    format: c_int,
}
mod kind {
    pub const END: i32 = 0;
    pub const API: i32 = 1;
    pub const GL_INIT: i32 = 2;
    pub const GL_TARGET: i32 = 3;
    pub const FLIP: i32 = 4;
    pub const WAIT: i32 = 12;
}
/// What `mpv_render_context_update` says when there is a new frame.
const HAS_FRAME: u64 = 1;

thread_local! {
    static STAGE: OnceCell<gtk::GLArea> = const { OnceCell::new() };
}

/// Without a window, for checks: the film plays, but nothing is drawn.
pub fn prepare(window: *mut c_void) -> Result<Vec<(&'static str, String)>, String> {
    if window.is_null() {
        return Ok(vec![("vo", "null".into())]);
    }
    // Safe: the shell hands over its living GtkWindow, on the main thread.
    let window: gtk::Window = unsafe { glib::translate::from_glib_none(window.cast::<gtk::ffi::GtkWindow>()) };
    let frame = window.child().and_then(|child| child.downcast::<gtk::Box>().ok()).ok_or("The window is not built as expected.")?;
    let page = frame.children().pop().ok_or("The window has no page.")?;

    let stage = gtk::GLArea::new();
    stage.set_auto_render(false);
    let layers = gtk::Overlay::new();
    frame.remove(&page);
    layers.add(&stage);
    layers.add_overlay(&page);
    frame.pack_start(&layers, true, true, 0);
    layers.show_all();
    page.grab_focus();
    STAGE.with(|kept| kept.set(stage)).map_err(|_| "There is a place for the picture already.")?;
    Ok(vec![("vo", "libmpv".into())])
}

/// Joins mpv and the surface. mpv gives up on the picture of a film that is opened before this.
pub fn begin(mpv: &Mpv) -> Result<(), String> {
    let Some(stage) = STAGE.with(|kept| kept.get().cloned()) else { return Ok(()) };
    static PAINTER: std::sync::OnceLock<Painter> = std::sync::OnceLock::new();
    let painter = unsafe { Library::new(mpv::path()?).and_then(|library| Painter::from(library)) }.map_err(|error| error.to_string())?;
    let painter = PAINTER.get_or_init(|| painter);

    stage.realize();
    stage.make_current();
    if let Some(error) = stage.error() {
        return Err(format!("The graphics driver does not bring OpenGL: {error}"));
    }
    let mut init = GlInit { address, context: std::ptr::null_mut() };
    let mut params = [
        Param { kind: kind::API, data: c"opengl".as_ptr().cast_mut().cast() },
        Param { kind: kind::GL_INIT, data: (&raw mut init).cast() },
        Param { kind: kind::END, data: std::ptr::null_mut() },
    ];
    let mut context: Raw = std::ptr::null_mut();
    let answer = unsafe { (painter.mpv_render_context_create)(&mut context, mpv.raw(), params.as_mut_ptr()) };
    if answer < 0 {
        return Err(format!("mpv cannot draw with this graphics driver: {}", error_text(answer)));
    }
    stage.connect_render(move |stage, _| {
        paint(painter, context, stage);
        glib::Propagation::Stop
    });
    extern "C" fn on_update(_: Raw) {
        if !IS_CALLED.swap(true, Ordering::AcqRel) {
            // After everything else that waits. On a slow graphics chip the film would otherwise leave no time for a click.
            on_main_thread(glib::Priority::LOW, || {
                IS_CALLED.store(false, Ordering::Release);
                UPDATE.with(|update| if let Some(update) = update.get() { update() });
            });
        }
    }
    static IS_CALLED: AtomicBool = AtomicBool::new(false);
    thread_local! {
        static UPDATE: OnceCell<Box<dyn Fn()>> = const { OnceCell::new() };
    }
    let _ = UPDATE.with(|update| {
        update.set(Box::new(move || {
            if unsafe { (painter.mpv_render_context_update)(context) } & HAS_FRAME != 0 {
                stage.queue_render();
            }
        }))
    });
    unsafe { (painter.mpv_render_context_set_update_callback)(context, Some(on_update), std::ptr::null_mut()) };
    Ok(())
}

fn paint(painter: &Painter, context: Raw, stage: &gtk::GLArea) {
    let scale = stage.scale_factor();
    let mut target = GlTarget { buffer: bound_buffer(), width: stage.allocated_width() * scale, height: stage.allocated_height() * scale, format: 0 };
    let (mut flip, mut wait): (c_int, c_int) = (1, 0);
    let mut params = [
        Param { kind: kind::GL_TARGET, data: (&raw mut target).cast() },
        Param { kind: kind::FLIP, data: (&raw mut flip).cast() },
        // The page is drawn by the same thread, so it never waits for a frame's moment.
        Param { kind: kind::WAIT, data: (&raw mut wait).cast() },
        Param { kind: kind::END, data: std::ptr::null_mut() },
    ];
    unsafe { (painter.mpv_render_context_render)(context, params.as_mut_ptr()) };
}

/// GTK draws into a buffer of its own, and only OpenGL knows its number.
fn bound_buffer() -> c_int {
    const DRAW_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
    let mut number = 0;
    let get = address(std::ptr::null_mut(), c"glGetIntegerv".as_ptr());
    if !get.is_null() {
        // Safe: this is the function's shape in every OpenGL.
        let get: extern "C" fn(u32, *mut c_int) = unsafe { std::mem::transmute(get) };
        get(DRAW_FRAMEBUFFER_BINDING, &mut number);
    }
    number
}

/// Where a function of OpenGL is. GTK uses EGL on Wayland and GLX on X11, and each only knows its own.
extern "C" fn address(_: Raw, name: *const c_char) -> Raw {
    type Find = unsafe extern "C" fn(*const c_char) -> Raw;
    struct Finder {
        find: Find,
        _library: Library,
    }
    static FINDER: std::sync::OnceLock<Option<Finder>> = std::sync::OnceLock::new();
    let finder = FINDER.get_or_init(|| unsafe {
        if let Ok(library) = Library::new("libEGL.so.1") {
            let current = library.get::<unsafe extern "C" fn() -> Raw>(b"eglGetCurrentContext\0").map(|current| current());
            if current.is_ok_and(|context| !context.is_null()) {
                let find = *library.get::<Find>(b"eglGetProcAddress\0").ok()?;
                return Some(Finder { find, _library: library });
            }
        }
        let library = Library::new("libGL.so.1").ok()?;
        let find = *library.get::<Find>(b"glXGetProcAddressARB\0").ok()?;
        Some(Finder { find, _library: library })
    });
    finder.as_ref().map_or(std::ptr::null_mut(), |finder| unsafe { (finder.find)(CStr::from_ptr(name).as_ptr()) })
}

/// Later, and never at once: whoever calls this may hold the player.
fn on_main_thread(priority: glib::Priority, work: fn()) {
    glib::idle_add_full(priority, move || {
        work();
        glib::ControlFlow::Break
    });
}

pub fn call_main_thread() {
    on_main_thread(glib::Priority::DEFAULT, crate::listen);
}
