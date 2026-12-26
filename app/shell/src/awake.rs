//! Keeps the computer from going to sleep while a film travels. The screen may go dark as always.

/// Awake for as long as this exists.
pub struct Awake(#[allow(dead_code)] Inner);

#[cfg(unix)]
type Inner = Option<Helper>;
/// A tool the system brings. The computer stays awake while it runs.
#[cfg(unix)]
struct Helper(std::process::Child);

#[cfg(unix)]
impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(target_os = "macos")]
pub fn keep() -> Awake {
    // With -w it also ends when the app does, however that happens.
    run(std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]))
}

#[cfg(target_os = "linux")]
pub fn keep() -> Awake {
    // `tail` ends when the app does, however that happens, and systemd-inhibit ends with it.
    let watch = format!("--pid={}", std::process::id());
    let why = ["--what=sleep", "--who=ScoutVision", "--why=A film is on its way", "tail", "-f", &watch, "/dev/null"];
    run(std::process::Command::new("systemd-inhibit").args(why))
}

#[cfg(unix)]
fn run(tool: &mut std::process::Command) -> Awake {
    Awake(tool.spawn().inspect_err(|error| eprintln!("the computer may go to sleep: {error}")).ok().map(Helper))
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
