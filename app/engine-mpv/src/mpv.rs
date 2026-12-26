//! libmpv, loaded while the app runs, and the few of its functions that are needed here.
//! The header is client.h of mpv (ISC licence). Nothing here knows about films.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::OnceLock;

use libloading::Library;

/// mpv's value of any kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    None,
    Text(String),
    Flag(bool),
    Int(i64),
    Double(f64),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
    Bytes(Vec<u8>),
}

impl Node {
    pub fn get(&self, key: &str) -> &Node {
        match self {
            Node::Map(entries) => entries.iter().find(|(name, _)| name == key).map_or(&Node::None, |(_, value)| value),
            _ => &Node::None,
        }
    }
    pub fn list(&self) -> &[Node] {
        if let Node::List(items) = self { items } else { &[] }
    }
    pub fn text(&self) -> Option<&str> {
        if let Node::Text(text) = self { Some(text) } else { None }
    }
    pub fn flag(&self) -> bool {
        *self == Node::Flag(true)
    }
    pub fn number(&self) -> Option<f64> {
        match self {
            Node::Int(value) => Some(*value as f64),
            Node::Double(value) => Some(*value),
            _ => None,
        }
    }
    pub fn int(&self) -> Option<i64> {
        self.number().map(|value| value.round() as i64)
    }
}

impl From<&str> for Node {
    fn from(text: &str) -> Self { Node::Text(text.into()) }
}
impl From<String> for Node {
    fn from(text: String) -> Self { Node::Text(text) }
}
impl From<bool> for Node {
    fn from(flag: bool) -> Self { Node::Flag(flag) }
}
impl From<f64> for Node {
    fn from(value: f64) -> Self { Node::Double(value) }
}
impl From<i64> for Node {
    fn from(value: i64) -> Self { Node::Int(value) }
}

/// What mpv reports, as far as it is needed here.
#[derive(Debug)]
pub enum Event {
    /// A film is being opened.
    StartFile,
    /// Its tracks are known.
    FileLoaded,
    /// The film is over or was stopped. The number is an error, or 0.
    EndFile { error: i32 },
    /// The first frame after opening or a jump.
    Restart,
    /// A property that is observed changed. `None` when it has no value now.
    Property { id: u64, name: String, value: Node },
    /// Words sent by `script-message`.
    Message(Vec<String>),
    Log(String),
    Shutdown,
}

// The C side.

#[repr(C)]
#[derive(Clone, Copy)]
union RawValue {
    text: *mut c_char,
    flag: c_int,
    int: i64,
    double: f64,
    list: *mut RawList,
    bytes: *mut RawBytes,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct RawNode {
    value: RawValue,
    format: c_int,
}
#[repr(C)]
struct RawList {
    count: c_int,
    values: *mut RawNode,
    keys: *mut *mut c_char,
}
#[repr(C)]
struct RawBytes {
    data: *mut c_void,
    size: usize,
}
#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}
#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}
#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
}
#[repr(C)]
struct RawMessage {
    count: c_int,
    args: *const *const c_char,
}
#[repr(C)]
struct RawLog {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
}

mod format {
    pub const NONE: i32 = 0;
    pub const STRING: i32 = 1;
    pub const FLAG: i32 = 3;
    pub const INT64: i32 = 4;
    pub const DOUBLE: i32 = 5;
    pub const NODE: i32 = 6;
    pub const ARRAY: i32 = 7;
    pub const MAP: i32 = 8;
    pub const BYTES: i32 = 9;
}

type Raw = *mut c_void;

macro_rules! functions {
    ($all:ident; $($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct $all { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* _library: Library }
        impl $all {
            unsafe fn from(library: Library) -> Result<Self, libloading::Error> {
                $(let $name = *library.get(concat!(stringify!($name), "\0").as_bytes())?;)*
                Ok(Self { $($name,)* _library: library })
            }
        }
    };
}

#[cfg(target_os = "linux")]
pub(crate) use functions;

functions! {
    Functions;
    mpv_create: fn() -> Raw;
    mpv_initialize: fn(Raw) -> c_int;
    mpv_terminate_destroy: fn(Raw);
    mpv_error_string: fn(c_int) -> *const c_char;
    mpv_set_option_string: fn(Raw, *const c_char, *const c_char) -> c_int;
    mpv_set_property_async: fn(Raw, u64, *const c_char, c_int, *mut c_void) -> c_int;
    mpv_get_property: fn(Raw, *const c_char, c_int, *mut c_void) -> c_int;
    mpv_command_node: fn(Raw, *mut RawNode, *mut RawNode) -> c_int;
    mpv_command_node_async: fn(Raw, u64, *mut RawNode) -> c_int;
    mpv_observe_property: fn(Raw, u64, *const c_char, c_int) -> c_int;
    mpv_unobserve_property: fn(Raw, u64) -> c_int;
    mpv_wait_event: fn(Raw, f64) -> *const RawEvent;
    mpv_set_wakeup_callback: fn(Raw, Option<extern "C" fn(*mut c_void)>, *mut c_void);
    mpv_request_log_messages: fn(Raw, *const c_char) -> c_int;
    mpv_free_node_contents: fn(*mut RawNode);
}

/// SV_MPV names the library for checks. Otherwise it lies beside the app, or where a Linux package puts it.
pub fn path() -> Result<PathBuf, String> {
    let name = if cfg!(windows) { "libmpv-2.dll" } else if cfg!(target_os = "linux") { "libmpv.so.2" } else { "libmpv.2.dylib" };
    // Always a full path: a bare name would make the system search other folders.
    std::env::var_os("SV_MPV").map(PathBuf::from).or_else(|| scoutvision_core::brought(name)).ok_or(format!("{name} is missing. Install ScoutVision again."))
}

fn library() -> Result<&'static Functions, String> {
    static LIBRARY: OnceLock<Result<Functions, String>> = OnceLock::new();
    LIBRARY
        .get_or_init(|| {
            let path = path()?;
            unsafe { Library::new(&path).and_then(|library| Functions::from(library)) }
                .map_err(|error| format!("{} did not load: {error}", path.display()))
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub fn error_text(code: i32) -> String {
    library().map_or_else(|error| error, |f| unsafe { read_text((f.mpv_error_string)(code)) })
}

/// One player. Every call is safe from any thread. Reading waits for the player, the rest does not.
pub struct Mpv {
    raw: Raw,
    f: &'static Functions,
}
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

impl Mpv {
    pub fn new(options: &[(&str, &str)]) -> Result<Self, String> {
        let f = library()?;
        let raw = unsafe { (f.mpv_create)() };
        if raw.is_null() {
            return Err("mpv did not start".into());
        }
        let mpv = Self { raw, f };
        for (name, value) in options {
            let (c_name, c_value) = (text(name), text(value));
            // An option of a newer or an older mpv is not worth failing for.
            let answer = unsafe { (f.mpv_set_option_string)(raw, c_name.as_ptr(), c_value.as_ptr()) };
            // Our mpv for Linux has no scripts at all, so there is nothing to switch off.
            if answer < 0 && !["load-scripts", "ytdl", "osc"].contains(name) {
                eprintln!("mpv does not take {name}={value}: {}", error_text(answer));
            }
        }
        match unsafe { (f.mpv_initialize)(raw) } {
            0.. => Ok(mpv),
            error => Err(format!("mpv did not start: {}", error_text(error))),
        }
    }

    #[cfg(target_os = "linux")]
    pub fn raw(&self) -> Raw {
        self.raw
    }

    pub fn log(&self, level: &str) {
        unsafe { (self.f.mpv_request_log_messages)(self.raw, text(level).as_ptr()) };
    }

    /// `callback` is called from any thread, and must do no more than wake another one.
    pub fn on_wakeup(&self, callback: extern "C" fn(*mut c_void)) {
        unsafe { (self.f.mpv_set_wakeup_callback)(self.raw, Some(callback), std::ptr::null_mut()) };
    }

    pub fn get(&self, name: &str) -> Node {
        let mut raw = RawNode { value: RawValue { int: 0 }, format: format::NONE };
        let answer = unsafe { (self.f.mpv_get_property)(self.raw, text(name).as_ptr(), format::NODE, (&raw mut raw).cast()) };
        if answer < 0 {
            return Node::None;
        }
        let node = unsafe { read_node(&raw) };
        unsafe { (self.f.mpv_free_node_contents)(&mut raw) };
        node
    }

    pub fn set(&self, name: &str, value: impl Into<Node>) {
        with_raw(&value.into(), |raw| unsafe {
            (self.f.mpv_set_property_async)(self.raw, 0, text(name).as_ptr(), format::NODE, (raw as *mut RawNode).cast())
        });
    }

    /// Runs a command and waits for its answer.
    pub fn ask(&self, words: &[Node]) -> Result<Node, String> {
        let mut answer = RawNode { value: RawValue { int: 0 }, format: format::NONE };
        let code = with_raw(&Node::List(words.to_vec()), |raw| unsafe { (self.f.mpv_command_node)(self.raw, raw, &mut answer) });
        if code < 0 {
            return Err(error_text(code));
        }
        let node = unsafe { read_node(&answer) };
        unsafe { (self.f.mpv_free_node_contents)(&mut answer) };
        Ok(node)
    }

    /// Runs a command without waiting for it.
    pub fn send(&self, command: Node) {
        with_raw(&command, |raw| unsafe { (self.f.mpv_command_node_async)(self.raw, 0, raw) });
    }

    pub fn observe(&self, id: u64, name: &str) {
        unsafe { (self.f.mpv_observe_property)(self.raw, id, text(name).as_ptr(), format::NODE) };
    }

    pub fn unobserve(&self, id: u64) {
        unsafe { (self.f.mpv_unobserve_property)(self.raw, id) };
    }

    /// The next thing that happened, or `None` when nothing does for that many seconds.
    /// Answers to `send` and `set` and other events of no interest are passed over.
    pub fn next(&self, patience: f64) -> Option<Event> {
        loop {
            let event = unsafe { &*(self.f.mpv_wait_event)(self.raw, patience) };
            return Some(match event.id {
                0 => return None,
                1 => Event::Shutdown,
                2 => unsafe {
                    let log = &*event.data.cast::<RawLog>();
                    Event::Log(format!("[{}] {}", read_text(log.prefix), read_text(log.text).trim_end()))
                },
                5 if event.error < 0 => Event::Log(format!("a command failed: {}", error_text(event.error))),
                6 => Event::StartFile,
                7 => {
                    let end = unsafe { &*event.data.cast::<RawEndFile>() };
                    Event::EndFile { error: if end.reason == 4 { end.error } else { 0 } }
                }
                8 => Event::FileLoaded,
                16 => {
                    let message = unsafe { &*event.data.cast::<RawMessage>() };
                    Event::Message((0..message.count as usize).map(|i| unsafe { read_text(*message.args.add(i)) }).collect())
                }
                21 => Event::Restart,
                22 => unsafe {
                    let property = &*event.data.cast::<RawProperty>();
                    let value = if property.format == format::NODE { read_node(&*property.data.cast()) } else { Node::None };
                    Event::Property { id: event.userdata, name: read_text(property.name), value }
                },
                _ => continue,
            });
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe { (self.f.mpv_terminate_destroy)(self.raw) };
    }
}

fn text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).expect("no zero bytes are left")
}

unsafe fn read_text(text: *const c_char) -> String {
    if text.is_null() { String::new() } else { CStr::from_ptr(text).to_string_lossy().into_owned() }
}

unsafe fn read_node(raw: &RawNode) -> Node {
    match raw.format {
        format::STRING => Node::Text(read_text(raw.value.text)),
        format::FLAG => Node::Flag(raw.value.flag != 0),
        format::INT64 => Node::Int(raw.value.int),
        format::DOUBLE => Node::Double(raw.value.double),
        format::ARRAY => {
            let list = &*raw.value.list;
            Node::List((0..list.count as usize).map(|i| read_node(&*list.values.add(i))).collect())
        }
        format::MAP => {
            let list = &*raw.value.list;
            Node::Map((0..list.count as usize).map(|i| (read_text(*list.keys.add(i)), read_node(&*list.values.add(i)))).collect())
        }
        format::BYTES => {
            let bytes = &*raw.value.bytes;
            Node::Bytes(std::slice::from_raw_parts(bytes.data.cast::<u8>(), bytes.size).to_vec())
        }
        _ => Node::None,
    }
}

/// Lends mpv a node for the length of one call. Everything it points to lives in `kept`.
fn with_raw<T>(node: &Node, call: impl FnOnce(&mut RawNode) -> T) -> T {
    #[derive(Default)]
    struct Kept {
        texts: Vec<CString>,
        lists: Vec<Box<RawList>>,
        values: Vec<Box<[RawNode]>>,
        keys: Vec<Box<[*mut c_char]>>,
    }
    impl Kept {
        fn text(&mut self, value: &str) -> *mut c_char {
            let value = text(value);
            let pointer = value.as_ptr().cast_mut();
            self.texts.push(value);
            pointer
        }
        fn list(&mut self, values: Vec<RawNode>, keys: Option<Vec<*mut c_char>>) -> *mut RawList {
            let mut values = values.into_boxed_slice();
            let mut keys = keys.map(Vec::into_boxed_slice);
            let mut list = Box::new(RawList {
                count: values.len() as c_int,
                values: values.as_mut_ptr(),
                keys: keys.as_mut().map_or(std::ptr::null_mut(), |keys| keys.as_mut_ptr()),
            });
            let pointer = &raw mut *list;
            self.values.push(values);
            self.keys.extend(keys);
            self.lists.push(list);
            pointer
        }
        fn node(&mut self, node: &Node) -> RawNode {
            let (format, value) = match node {
                Node::None | Node::Bytes(_) => (format::NONE, RawValue { int: 0 }),
                Node::Text(value) => (format::STRING, RawValue { text: self.text(value) }),
                Node::Flag(value) => (format::FLAG, RawValue { flag: c_int::from(*value) }),
                Node::Int(value) => (format::INT64, RawValue { int: *value }),
                Node::Double(value) => (format::DOUBLE, RawValue { double: *value }),
                Node::List(items) => {
                    let values = items.iter().map(|item| self.node(item)).collect();
                    (format::ARRAY, RawValue { list: self.list(values, None) })
                }
                Node::Map(entries) => {
                    let keys = entries.iter().map(|(key, _)| self.text(key)).collect();
                    let values = entries.iter().map(|(_, value)| self.node(value)).collect();
                    (format::MAP, RawValue { list: self.list(values, Some(keys)) })
                }
            };
            RawNode { value, format }
        }
    }
    let mut kept = Kept::default();
    let mut raw = kept.node(node);
    call(&mut raw)
}
