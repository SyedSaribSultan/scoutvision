//! SV_LOG=1, for checks: every command, answer, engine call and event as one JSON line on stdout.
//! Commands can then also be sent in, one JSON line each on stdin, and travel through the web page
//! exactly like the interface's own: {"command": "neighbours", "args": {}}.
//! The command "close" presses the window's close button.

use std::io::{BufRead, IsTerminal, Write};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

static ON: LazyLock<bool> = LazyLock::new(|| std::env::var_os("SV_LOG").is_some());

/// Writes {"<what>": "<name>", "with": <value>, "at": <seconds since 1970>}.
pub fn line(what: &str, name: &str, value: impl Serialize) {
    if *ON {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        let _ = writeln!(std::io::stdout().lock(), "{}", json!({ what: name, "with": value, "at": at }));
    }
}

#[derive(Deserialize)]
struct Sent {
    command: String,
    #[serde(default)]
    args: Value,
}

pub fn listen(app: &AppHandle) {
    // Reading a terminal from the background would stop the app.
    if !*ON || std::io::stdin().is_terminal() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        for text in std::io::stdin().lock().lines().map_while(Result::ok) {
            match serde_json::from_str::<Sent>(&text) {
                Ok(sent) => {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || perform(&handle, sent));
                }
                Err(error) => eprintln!("not a command: {text}: {error}"),
            }
        }
    });
}

fn perform(app: &AppHandle, sent: Sent) {
    let Some(window) = app.get_webview_window("main") else { return };
    if sent.command == "close" {
        let _ = window.close();
        return;
    }
    let args = if sent.args.is_null() { json!({}) } else { sent.args };
    let _ = window.eval(format!("window.__TAURI_INTERNALS__.invoke({}, {args}).catch(() => {{}})", json!(sent.command)));
}
