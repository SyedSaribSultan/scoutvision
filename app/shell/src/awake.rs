//! Keeps the computer from going to sleep while a film travels. The screen may go dark as always.

/// Awake for as long as this exists.
pub struct Awake(#[allow(dead_code)] Inner);

#[cfg(target_os = "macos")]
type Inner = Option<Caffeinate>;
#[cfg(target_os = "macos")]
struct Caffeinate(std::process::Child);

#[cfg(target_os = "macos")]
impl Drop for Caffeinate {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(target_os = "macos")]
pub fn keep() -> Awake {
    // macOS brings this tool. With -w it also ends when the app does, however that happens.
    let started = std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).spawn();
    Awake(started.inspect_err(|error| eprintln!("the computer may go to sleep: {error}")).ok().map(Caffeinate))
}

#[cfg(windows)]
type Inner = std::sync::mpsc::Sender<()>;

#[cfg(windows)]
pub fn keep() -> Awake {
    use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
    // Windows ties the wish to a thread, so one stands there until it is no longer needed.
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        let _ = receiver.recv();
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    });
    Awake(sender)
}
