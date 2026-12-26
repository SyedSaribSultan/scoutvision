//! What is open, the steps that open it, and the keeping of its place.
//!
//! Two rules keep this safe. Engine calls happen on the main thread, except `probe`. And no lock is
//! held during an engine call, because the engine may send events before it returns.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rfd::AsyncFileDialog;
use scoutvision_core::{
    choose_tracks, identify, resume_position, subtitles_beside, with_kept, Command, EngineOpen, Error, ErrorKind,
    ExternalSubtitle, Film, PlayState, PlayerError, PlayerEvent, Probe, SavedSubtitle, SettingsPatch, Snapshot, Store,
    SubtitleMode, SubtitleSlot, VIDEO,
};
use tauri::async_runtime::{channel, spawn, spawn_blocking};
use tauri::{AppHandle, Emitter, Manager};

use crate::stills::Stills;
use crate::words::Words;
use crate::{engine, log};

const KEEP_EVERY: Duration = Duration::from_secs(5);

const SUBTITLES: &[&str] = &["srt", "ass", "ssa", "vtt", "sup", "sub", "idx"];

pub struct Player {
    store: Mutex<Store>,
    now: Mutex<Now>,
    pub stills: Stills,
}

struct Now {
    /// The film in the engine. Engine events are passed on only while there is one.
    film: Option<Film>,
    /// The state and error to show while there is no film.
    state: PlayState,
    error: Option<PlayerError>,
    /// Counts openings, so that a probe that finishes late can tell it was overtaken.
    turn: u64,
    volume: f64,
    volume_changed: bool,
    muted: bool,
    audio_delay: f64,
    subtitle_delay: f64,
    /// The subtitle files beside the film and from the web, to save a picked one by its name.
    beside: Vec<ExternalSubtitle>,
    kept_at: Instant,
    /// The line in the history for this time of watching. None until something was watched.
    view: Option<i64>,
    /// Seconds watched since they were last written there, and the place they are counted from.
    seen: f64,
    seen_to: f64,
    /// Whether the window is there. A film asked for earlier waits in `waiting`.
    started: bool,
    waiting: Option<PathBuf>,
}

impl Player {
    pub fn new(store: Store) -> Self {
        let volume = store.settings().map_or(1.0, |settings| settings.volume);
        let now = Now {
            film: None,
            state: PlayState::Idle,
            error: None,
            turn: 0,
            volume,
            volume_changed: false,
            muted: false,
            audio_delay: 0.0,
            subtitle_delay: 0.0,
            beside: vec![],
            kept_at: Instant::now(),
            view: None,
            seen: 0.0,
            seen_to: 0.0,
            started: false,
            waiting: None,
        };
        Self { store: Mutex::new(store), now: Mutex::new(now), stills: Stills::new() }
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap()
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap()
    }

    pub fn film(&self) -> Option<Film> {
        self.now().film.clone()
    }

    /// The window is there. Returns the film that was asked for before it was.
    pub fn start(&self) -> Option<PathBuf> {
        let mut now = self.now();
        now.started = true;
        now.waiting.take()
    }

    /// Saves the volume if it changed. Not done on every step of a drag along the slider.
    pub fn keep_volume(&self) {
        let volume = {
            let mut now = self.now();
            std::mem::take(&mut now.volume_changed).then_some(now.volume)
        };
        if volume.is_some() {
            report(self.store().set_settings(&SettingsPatch { volume, ..Default::default() }));
        }
    }
}

/// Opens a film nobody waits for: from Finder, the Dock or the command line. A failure arrives as an event.
pub fn open_unasked(app: &AppHandle, path: PathBuf) {
    let player = app.state::<Player>();
    let mut now = player.now();
    if !now.started {
        now.waiting = Some(path);
        return;
    }
    let app = app.clone();
    spawn(async move { open(&app, path, None).await });
}

/// Opens a film in the steps of docs/CONTRACT.md. A film opened meanwhile wins, and that is not a failure.
/// It starts at `at` seconds, or without that where the viewer stopped.
pub async fn open(app: &AppHandle, path: PathBuf, at: Option<f64>) -> Result<(), String> {
    let handle = app.clone();
    open_with(app, at, move || read(&handle, &path)).await
}

/// Opens a film that is still arriving. It cannot be recognised by its content yet, but the friend's app said what it is.
/// `beside` is where its subtitle files lie.
pub async fn open_arriving(app: &AppHandle, film: Film, beside: PathBuf, at: Option<f64>) -> Result<(), String> {
    let kept = app.state::<Words>().folder(&film);
    open_with(app, at, move || {
        let probe = engine::probe(&film.path).map_err(|message| PlayerError { kind: ErrorKind::CannotOpen, message })?;
        Ok(Read { film, probe, external_subtitles: with_kept(subtitles_beside(beside), &kept) })
    })
    .await
}

async fn open_with(app: &AppHandle, at: Option<f64>, read: impl FnOnce() -> Result<Read, PlayerError> + Send + 'static) -> Result<(), String> {
    let turn = on_main(app, begin).await;
    let read = spawn_blocking(read).await.map_err(|e| e.to_string())?;
    on_main(app, move |app| {
        if app.state::<Player>().now().turn != turn {
            return Ok(());
        }
        match read {
            Ok(read) => play(app, read, at),
            Err(error) => fail(app, error),
        }
    })
    .await
}

/// Leaves the film that is open, and shows that another is on its way.
fn begin(app: &AppHandle) -> u64 {
    leave(app);
    let player = app.state::<Player>();
    let turn = {
        let mut now = player.now();
        now.turn += 1;
        now.state = PlayState::Loading;
        now.error = None;
        now.turn
    };
    send(app, PlayerEvent::State { state: PlayState::Loading });
    turn
}

struct Read {
    film: Film,
    probe: Probe,
    external_subtitles: Vec<ExternalSubtitle>,
}

/// Everything that reads the disk. Runs on a worker thread.
fn read(app: &AppHandle, path: &Path) -> Result<Read, PlayerError> {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let film = identify(&path).map_err(|error| PlayerError {
        kind: match &error {
            Error::File(e) if e.kind() == std::io::ErrorKind::NotFound => ErrorKind::NotFound,
            _ => ErrorKind::CannotOpen,
        },
        message: error.to_string(),
    })?;
    let probe =
        engine::probe(&film.path).map_err(|message| PlayerError { kind: ErrorKind::CannotOpen, message })?;
    let external_subtitles = with_kept(subtitles_beside(&path), &app.state::<Words>().folder(&film));
    Ok(Read { film, probe, external_subtitles })
}

fn play(app: &AppHandle, read: Read, at: Option<f64>) -> Result<(), String> {
    let Read { film, probe, external_subtitles } = read;
    let player = app.state::<Player>();
    let (settings, saved) = {
        let store = player.store();
        report(store.opened(&film));
        (report(store.settings()).unwrap_or_default(), report(store.saved(&film.id)).unwrap_or_default())
    };
    let tracks = choose_tracks(&probe, &external_subtitles, &settings, &saved);
    let start_position = at.unwrap_or_else(|| resume_position(saved.position, saved.duration));
    let request = {
        let mut now = player.now();
        now.film = Some(film.clone());
        now.audio_delay = saved.audio_delay;
        now.subtitle_delay = saved.subtitle_delay;
        now.beside = external_subtitles.clone();
        now.kept_at = Instant::now();
        (now.view, now.seen, now.seen_to) = (None, 0.0, start_position);
        EngineOpen {
            path: film.path.clone(),
            title: film.title.clone(),
            subtitle: film.subtitle.clone(),
            start_position,
            audio_id: tracks.audio_id,
            subtitle_id: tracks.subtitle_id,
            external_subtitles,
            heights: settings.heights,
            clear_voices: settings.clear_voices,
            night_sound: settings.night_sound,
            volume: now.volume,
            muted: now.muted,
        }
    };
    send(app, PlayerEvent::Opened { film });
    engine::open(&request);
    if saved.audio_delay != 0.0 {
        engine::command(&Command::AudioDelay { seconds: saved.audio_delay });
    }
    if saved.subtitle_delay != 0.0 {
        engine::command(&Command::SubtitleDelay { seconds: saved.subtitle_delay });
    }
    Ok(())
}

fn fail(app: &AppHandle, error: PlayerError) -> Result<(), String> {
    engine::command(&Command::Stop);
    {
        let player = app.state::<Player>();
        let mut now = player.now();
        now.state = PlayState::Error;
        now.error = Some(error.clone());
    }
    let message = error.message.clone();
    send(app, PlayerEvent::Error { error });
    send(app, PlayerEvent::State { state: PlayState::Error });
    Err(message)
}

/// A command from the interface or the menu bar. Choices made by hand are remembered for the film.
pub fn command(app: &AppHandle, command: Command) {
    if crate::together::takes(app, &command) {
        return;
    }
    let player = app.state::<Player>();
    let film = player.film();
    {
        let mut now = player.now();
        match command {
            Command::Volume { volume } => {
                now.volume = volume.clamp(0.0, 1.0);
                now.volume_changed = true;
            }
            Command::Mute { muted } => now.muted = muted,
            Command::AudioDelay { seconds } => now.audio_delay = seconds,
            Command::SubtitleDelay { seconds } => now.subtitle_delay = seconds,
            _ => {}
        }
    }
    let Some(film) = film else {
        // The volume can be set before any film is open.
        if matches!(command, Command::Volume { .. } | Command::Mute { .. }) {
            let (volume, muted) = {
                let now = player.now();
                (now.volume, now.muted)
            };
            send(app, PlayerEvent::Volume { volume, muted });
        }
        return;
    };
    match command {
        Command::AudioTrack { id } => {
            report(player.store().save_audio(&film.id, id));
        }
        Command::SubtitleTrack { slot: SubtitleSlot::Main, id, brief: false } => {
            let choice = SavedSubtitle::picked(id, &player.now().beside);
            // On or off counts for the next film too. Without subtitles, lines in another language still get theirs.
            let subtitles = if id.is_some() { SubtitleMode::On } else { SubtitleMode::Forced };
            let store = player.store();
            report(store.save_subtitle(&film.id, choice));
            report(store.set_settings(&SettingsPatch { subtitles: Some(subtitles), ..SettingsPatch::default() }));
        }
        Command::AudioDelay { .. } | Command::SubtitleDelay { .. } => {
            let (audio, subtitles) = {
                let now = player.now();
                (now.audio_delay, now.subtitle_delay)
            };
            report(player.store().save_delays(&film.id, audio, subtitles));
        }
        Command::Stop => {
            leave(app);
            player.now().state = PlayState::Idle;
        }
        _ => {}
    }
    engine::command(&command);
    if command == Command::Stop {
        send(app, PlayerEvent::State { state: PlayState::Idle });
    }
}

/// Everything known right now.
pub fn snapshot(app: &AppHandle) -> Snapshot {
    let player = app.state::<Player>();
    if let Some(film) = player.film() {
        if let Some(engine) = engine::snapshot() {
            return Snapshot { film: Some(film), ..engine };
        }
    }
    let now = player.now();
    Snapshot { state: now.state, error: now.error.clone(), volume: now.volume, muted: now.muted, ..nothing() }
}

/// The snapshot with no film.
pub fn nothing() -> Snapshot {
    Snapshot {
        film: None,
        state: PlayState::Idle,
        position: 0.0,
        buffered: 0.0,
        duration: 0.0,
        audio: vec![],
        subtitles: vec![],
        audio_id: None,
        subtitle_id: None,
        second_subtitle_id: None,
        chapters: vec![],
        picture: None,
        sound: None,
        first_frame: false,
        volume: 1.0,
        muted: false,
        speed: 1.0,
        audio_delay: 0.0,
        subtitle_delay: 0.0,
        error: None,
    }
}

/// Called by the engine, on the main thread.
pub fn on_engine_event(app: &AppHandle, event: PlayerEvent) {
    let keep = {
        let player = app.state::<Player>();
        let mut now = player.now();
        if now.film.is_none() {
            return;
        }
        let keep = match event {
            PlayerEvent::State { state } => matches!(state, PlayState::Paused | PlayState::Ended),
            PlayerEvent::Position { position, .. } => {
                // A step longer than this was a jump, and nobody watched what lies between.
                let step = position - now.seen_to;
                if (0.0..2.5).contains(&step) {
                    now.seen += step;
                }
                now.seen_to = position;
                now.kept_at.elapsed() >= KEEP_EVERY
            }
            _ => false,
        };
        if keep {
            now.kept_at = Instant::now();
        }
        keep
    };
    send(app, event);
    if keep {
        // Keeping asks the engine for a snapshot, which has to wait until it is done sending.
        let app = app.clone();
        spawn(async move { on_main(&app, keep_place).await });
    }
}

/// Ends the time with the open film, if there is one: silence, its place saved, and a still of where it was.
pub fn leave(app: &AppHandle) {
    let place = keep_place(app);
    let player = app.state::<Player>();
    let Some(film) = player.now().film.take() else { return };
    engine::command(&Command::Pause);
    let Some(position) = place else { return };
    crate::together::left(app, &film);
    // A still reads all over the film, and this one is not all here.
    if is_arriving(&film) {
        return;
    }
    let still = report(player.store().still_path(&film.id)).flatten();
    if let Some(still) = still {
        player.stills.take(film, position, still);
    }
}

/// Its path is the address of a film on its way, not a file.
pub fn is_arriving(film: &Film) -> bool {
    film.path.starts_with("http://127.0.0.1:")
}

/// Saves how far the film is. Returns the place, unless the film ended: that is saved as its very end,
/// which counts as finished.
fn keep_place(app: &AppHandle) -> Option<f64> {
    let player = app.state::<Player>();
    player.keep_volume();
    let film = player.film()?;
    let Snapshot { state, position, duration, first_frame, .. } = engine::snapshot()?;
    let ended = state == PlayState::Ended;
    // Before the first frame the position is not yet where the film will start.
    if !ended && !first_frame {
        return None;
    }
    let position = if ended { duration } else { position };
    log::line("saved", &film.title, position);
    report(player.store().save_position(&film.id, position, duration));
    keep_view(&player, &film, ended);
    (!ended).then_some(position)
}

/// Writes what was watched since the last time into the history.
fn keep_view(player: &Player, film: &Film, ended: bool) {
    let (seen, view) = {
        let mut now = player.now();
        (std::mem::take(&mut now.seen), now.view)
    };
    if seen == 0.0 {
        return;
    }
    let store = player.store();
    let Some(view) = view.or_else(|| report(store.view(film))) else { return };
    report(store.watched(view, seen, ended));
    drop(store);
    // Watched again after its end, it is another view.
    player.now().view = Some(view).filter(|_| !ended);
}

pub async fn pick_film(app: &AppHandle) -> Result<(), String> {
    match pick(app, |dialog| dialog.add_filter("Films", VIDEO).pick_file()).await {
        Some(path) => open(app, path, None).await,
        None => Ok(()),
    }
}

pub async fn pick_subtitle(app: &AppHandle) {
    if let Some(path) = pick(app, |dialog| dialog.add_filter("Subtitles", SUBTITLES).pick_file()).await {
        let path = path.to_string_lossy().into_owned();
        on_main(app, move |app| command(app, Command::AddSubtitle { path, language: None })).await;
    }
}

pub async fn pick_folder(app: &AppHandle) -> Option<PathBuf> {
    pick(app, |dialog| dialog.pick_folder()).await
}

async fn pick<F>(app: &AppHandle, ask: impl FnOnce(AsyncFileDialog) -> F + Send + 'static) -> Option<PathBuf>
where
    F: Future<Output = Option<rfd::FileHandle>> + Send + 'static,
{
    // The menu bar and the interface both answer to Cmd+O.
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::Relaxed) {
        return None;
    }
    let dialog = on_main(app, move |_| ask(AsyncFileDialog::new())).await;
    let picked = dialog.await;
    OPEN.store(false, Ordering::Relaxed);
    Some(picked?.path().to_path_buf())
}

fn send(app: &AppHandle, event: PlayerEvent) {
    log::line("event", "player", &event);
    if let Err(error) = app.emit("player", event) {
        eprintln!("an event did not reach the interface: {error}");
    }
}

/// Runs something on the main thread and waits for its result.
pub async fn on_main<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&AppHandle) -> T + Send + 'static) -> T {
    let (sender, mut receiver) = channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || drop(sender.try_send(work(&handle)))).expect("the app is running");
    receiver.recv().await.expect("the main thread answers")
}

/// A film plays on when its place cannot be saved, so such an error is only written down.
fn report<T>(result: scoutvision_core::Result<T>) -> Option<T> {
    result.inspect_err(|error| eprintln!("{error}")).ok()
}
