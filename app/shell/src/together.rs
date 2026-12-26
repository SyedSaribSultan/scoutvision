//! Sharing films and watching together: the bridge between `app/share`, the player and the interface.
//! In a party the buttons do not reach the engine. They go to the room, and the player follows the room.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use scoutvision_core::{choose_tracks, identify, subtitles_beside, Command, DynamicRange, Film, Picture, PlayState, Probe, SettingsPatch, Snapshot, SubtitleKind, SubtitleTrack};
use scoutvision_share::{is_invite, is_link, ArrivingState, Beside, Config, FilmCard, Inside, Kind, LinkView, Network, Opens, PartyStage, Quality, SendingState, Share, Source, Target, View, Wants};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::Answer;
use crate::awake::{self, Awake};
use crate::player::{self, Player};
use crate::{engine, library, log};

/// How often the interface hears news, and how often the player is held in step.
const TELL: Duration = Duration::from_millis(250);
const STEP: Duration = Duration::from_millis(200);
/// Further away than this, the player jumps. Closer, it runs a little faster or slower, which nobody hears.
const JUMP: f64 = 1.5;
const LOOSE: f64 = 0.12;
const TIGHT: f64 = 0.04;
const HURRY: f64 = 0.04;
/// After a start or a jump the player may be further behind. A short, stronger hurry is better than a long one.
const FAR: f64 = 0.4;
const RUSH: f64 = 0.1;
/// Seconds from opening a film to its first picture, and the same for a lighter copy. The room goes on meanwhile.
const OPENS_IN: f64 = 1.0;
const LIGHTER_OPENS_IN: f64 = 0.2;
/// A film from a link that could not be looked into is looked into again after this long.
const LOOK_AGAIN: Duration = Duration::from_secs(30);
/// Nothing travelled for this long: the computer may sleep, and a window that waited for it closes.
const QUIET: Duration = Duration::from_secs(20);
/// A subtitle file larger than this is not one.
const LARGEST_SUBTITLE: u64 = 4 << 20;

pub struct Together {
    share: Share,
    now: Mutex<Now>,
    /// What the viewer said about closing the window while friends still need this computer.
    closing: Mutex<Closing>,
    /// Films from links that were looked into. Nobody knew how long they are.
    looked: Mutex<HashMap<String, Looked>>,
}

struct Looked {
    at: Instant,
    /// 0 while nobody knows.
    duration: f64,
    picture: Option<Picture>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Closing {
    #[default]
    NotAsked,
    Now,
    WhenSent,
}

#[derive(Default)]
struct Now {
    /// The film the party opened here and where from, so that it opens only once.
    opened: Option<(String, Opens)>,
    /// When the player last jumped, and since when it has been waiting for the internet.
    jumped: Option<Instant>,
    dry: Option<Instant>,
    told_dry: bool,
}

/// The view, and what only the shell knows about it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    #[serde(flatten)]
    view: View,
    /// The party's film in this computer's own library.
    mine: Option<PathBuf>,
    /// What the film of the link looks like, once that is known.
    link_picture: Option<Picture>,
}

pub fn start(app: &AppHandle, data: &Path) {
    let changed = Arc::new(AtomicBool::new(true));
    let tell = changed.clone();
    let config = Config {
        data: data.to_path_buf(),
        library: library::folder(app),
        network: Network::Internet,
        maker: maker(),
        // Checks set this, to see what a weak line does.
        upload: std::env::var("SV_UPLOAD").ok().and_then(|bytes| bytes.parse().ok()),
        changed: Arc::new(move || tell.store(true, Ordering::Relaxed)),
    };
    let share = tauri::async_runtime::block_on(async { Share::start(config) });
    app.manage(Together { share, now: Mutex::default(), closing: Mutex::default(), looked: Mutex::default() });
    let handle = app.clone();
    tauri::async_runtime::spawn(async move { tell_interface(&handle, &changed).await });
    let handle = app.clone();
    tauri::async_runtime::spawn(async move { keep_in_step(&handle).await });
}

/// The ffmpeg that makes lighter copies lies beside the program. Without it, films go out as they are.
fn maker() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
    beside.is_file().then_some(beside)
}

/// The longest that quitting waits for the goodbyes.
const GOODBYE: Duration = Duration::from_secs(1);

pub fn stop(app: &AppHandle) {
    let share = door(app);
    let _ = tauri::async_runtime::block_on(async { tokio::time::timeout(GOODBYE, share.stop()).await });
}

async fn tell_interface(app: &AppHandle, changed: &AtomicBool) {
    // Which film was looked for in the library, and what was found.
    let mut looked: Option<(String, Option<PathBuf>)> = None;
    let mut last = String::new();
    let mut awake: Option<Awake> = None;
    let mut quiet_since = Instant::now();
    let mut told = Instant::now();
    // Films from links that lie in the library already.
    let mut landed = HashSet::new();
    loop {
        tokio::time::sleep(TELL).await;
        // While something travels, the time that is left changes by itself.
        if !changed.swap(false, Ordering::Relaxed) && (awake.is_none() || told.elapsed() < Duration::from_secs(1)) {
            continue;
        }
        told = Instant::now();
        let view = app.state::<Together>().share.view();
        look_into(app, &view);
        for (id, path) in view.arriving.iter().filter(|film| film.kind != Kind::Friend).filter_map(|film| Some((&film.id, lies_at(&film.state)?))) {
            if landed.insert(id.clone()) {
                carry_over(app, id.clone(), path);
            }
        }
        let travels = is_needed(&view) || view.arriving.iter().any(|film| matches!(film.state, ArrivingState::Arriving { .. }));
        if travels {
            quiet_since = Instant::now();
            awake.get_or_insert_with(awake::keep);
        } else if quiet_since.elapsed() > QUIET {
            awake = None;
            if *app.state::<Together>().closing.lock().unwrap() == Closing::WhenSent {
                close(app, Closing::Now);
            }
        }
        let film = view.party.as_ref().filter(|party| !party.is_host).and_then(|party| party.film.clone());
        if looked.as_ref().map(|(id, _)| id) != film.as_ref().map(|film| &film.id) {
            looked = match film {
                Some(film) => {
                    let (handle, id) = (app.clone(), film.id.clone());
                    let found = tauri::async_runtime::spawn_blocking(move || library::find(&handle, &film.id, film.size)).await;
                    Some((id, found.unwrap_or(None)))
                }
                None => None,
            };
        }
        let shown = Shown { mine: looked.as_ref().and_then(|(_, path)| path.clone()), link_picture: link_picture(app, &view), view };
        let text = serde_json::to_string(&shown).unwrap_or_default();
        if text != last {
            log::line("event", "share", &shown);
            let _ = app.emit("share", &shown);
            last = text;
        }
    }
}

/// Finds out how long a film from a link is, and what its picture is like, as soon as its start and its end are here.
/// The address waits for those parts by itself.
fn look_into(app: &AppHandle, view: &View) {
    let link = match &view.link {
        Some(LinkView::Found(found)) if found.from.is_some() && found.duration == 0.0 => Some(found.id.clone()),
        _ => None,
    };
    let arriving = view.arriving.iter().filter(|film| film.kind != Kind::Friend && film.duration == 0.0 && matches!(film.state, ArrivingState::Arriving { .. }) && film.has_ends);
    for id in arriving.map(|film| film.id.clone()).chain(link) {
        let together = app.state::<Together>();
        let mut looked = together.looked.lock().unwrap();
        match looked.get(&id) {
            // The same link once more.
            Some(before) if before.duration > 0.0 => {
                door(app).measured(&id, before.duration);
                continue;
            }
            Some(before) if before.at.elapsed() < LOOK_AGAIN => continue,
            _ => {}
        }
        looked.insert(id.clone(), Looked { at: Instant::now(), duration: 0.0, picture: None });
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let share = door(&app);
            let Ok(address) = share.address(&id).await else { return };
            let probe = tauri::async_runtime::spawn_blocking(move || engine::probe(&address)).await;
            match probe.map_err(|e| e.to_string()).and_then(|probe| probe) {
                Ok(probe) => {
                    let looked = Looked { at: Instant::now(), duration: probe.duration, picture: probe.picture };
                    app.state::<Together>().looked.lock().unwrap().insert(id.clone(), looked);
                    if probe.duration > 0.0 {
                        share.measured(&id, probe.duration);
                    }
                }
                Err(error) => eprintln!("the film from the link could not be looked into yet: {error}"),
            }
        });
    }
}

fn link_picture(app: &AppHandle, view: &View) -> Option<Picture> {
    let Some(LinkView::Found(found)) = &view.link else { return None };
    app.state::<Together>().looked.lock().unwrap().get(&found.id).and_then(|looked| looked.picture.clone())
}

/// The place of a film that has arrived in the library.
fn lies_at(state: &ArrivingState) -> Option<PathBuf> {
    match state {
        ArrivingState::InLibrary { path } => Some(PathBuf::from(path)).filter(|path| path.is_file()),
        _ => None,
    }
}

/// While it arrived, a torrent's film had another id. Its place and its choices go over to the file.
fn carry_over(app: &AppHandle, id: String, path: PathBuf) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let moved = identify(&path).and_then(|film| app.state::<Player>().store().is_now(&id, &film));
        if let Err(error) = moved {
            eprintln!("what was remembered about the film stayed behind: {error}");
        }
    });
}

/// Opens the party's film when it is time, and keeps the player where the room is.
async fn keep_in_step(app: &AppHandle) {
    loop {
        tokio::time::sleep(STEP).await;
        let together = app.state::<Together>();
        let Some((film, from)) = together.share.film_to_open() else {
            if together.share.target().is_none() {
                let before = std::mem::take(&mut *together.now.lock().unwrap());
                if before.opened.is_some() {
                    player::on_main(app, |_| engine::command(&Command::Speed { speed: 1.0 })).await;
                }
            }
            continue;
        };
        let before = together.now.lock().unwrap().opened.replace((film.id.clone(), from));
        let is_new = before.as_ref().is_none_or(|(id, _)| *id != film.id);
        let is_open = app.state::<Player>().film().is_some_and(|open| open.id == film.id);
        // Another quality comes from another address. The player opens that one, and goes on where the room is.
        let has_moved = is_open && !is_new && before.is_some_and(|(_, was)| was != from);
        if is_new && !is_open || has_moved {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = open(&app, film, from).await {
                    eprintln!("the party's film did not open: {error}");
                }
            });
        } else if is_open {
            player::on_main(app, follow).await;
        }
    }
}

async fn open(app: &AppHandle, film: FilmCard, from: Opens) -> Result<(), String> {
    let opens_in = if from == Opens::Lighter { LIGHTER_OPENS_IN } else { OPENS_IN };
    let at = Some(door(app).target().map_or(0.0, |target| target.position + if target.playing { opens_in } else { 0.0 }));
    if from != Opens::Mine {
        return open_arriving(app, film.id, film.title, film.subtitle, at).await;
    }
    let (handle, id) = (app.clone(), film.id.clone());
    // The host's film may lie outside the library.
    let path = match door(app).path_of(&film.id) {
        Some(path) => path,
        None => tauri::async_runtime::spawn_blocking(move || library::find(&handle, &id, film.size)).await.map_err(|e| e.to_string())?.ok_or("The film is no longer there.")?,
    };
    player::open(app, path, at).await
}

async fn open_arriving(app: &AppHandle, id: String, title: String, subtitle: Option<String>, at: Option<f64>) -> Result<(), String> {
    let share = door(app);
    let address = share.address(&id).await.map_err(|e| e.to_string())?;
    let beside = share.beside(&id).ok_or("The film is gone.")?;
    let film = Film { id, path: address, title, subtitle };
    player::open_arriving(app, film, beside, at).await
}

/// One look at the player, on the main thread.
fn follow(app: &AppHandle) {
    let together = app.state::<Together>();
    let (Some(Snapshot { state, position, first_frame, duration, speed, .. }), Some(target)) = (engine::snapshot(), together.share.target()) else {
        // The party has not started. The film stands at its first picture.
        if engine::snapshot().is_some_and(|now| now.first_frame && now.state == PlayState::Playing) {
            engine::command(&Command::Pause);
        }
        return;
    };
    if !first_frame {
        return;
    }
    if let Some(film) = app.state::<Player>().film().filter(player::is_arriving) {
        together.share.playhead(&film.id, position);
    }
    let mut now = together.now.lock().unwrap();
    // Running dry for half a second is worth telling the others.
    let is_dry = state == PlayState::Waiting;
    now.dry = if is_dry { now.dry.or(Some(Instant::now())) } else { None };
    let tell_dry = now.dry.is_some_and(|since| since.elapsed() > Duration::from_millis(500));
    if tell_dry != now.told_dry {
        now.told_dry = tell_dry;
        together.share.dry(tell_dry);
    }
    let has_settled = now.jumped.is_none_or(|at| at.elapsed() > Duration::from_secs(2));
    let step = next_step(&target, state, position, duration, has_settled, Some(speed).filter(|speed| *speed != 1.0));
    if step == Step::Jump {
        now.jumped = Some(Instant::now());
    }
    drop(now);
    match step {
        Step::Nothing => {}
        Step::Play => engine::command(&Command::Play),
        Step::Pause => engine::command(&Command::Pause),
        Step::Jump => engine::command(&Command::Seek { position: target.position, exact: true }),
        Step::Speed(speed) => engine::command(&Command::Speed { speed }),
    }
}

#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Play,
    Pause,
    Jump,
    Speed(f64),
}

/// `speed` is the player's own, and None when it is the normal one.
fn next_step(target: &Target, state: PlayState, position: f64, duration: f64, has_settled: bool, speed: Option<f64>) -> Step {
    if matches!(state, PlayState::Loading | PlayState::Seeking | PlayState::Waiting | PlayState::Error | PlayState::Idle) {
        return Step::Nothing;
    }
    if state == PlayState::Ended {
        // Somebody jumped back after the end.
        return if target.position < duration - 5.0 && has_settled { Step::Jump } else { Step::Nothing };
    }
    let away = position - target.position;
    match (target.playing, state) {
        (true, PlayState::Paused) => Step::Play,
        (false, PlayState::Playing) => Step::Pause,
        (false, _) if away.abs() > LOOSE && has_settled => Step::Jump,
        (false, _) => Step::Nothing,
        _ if away.abs() > JUMP => if has_settled { Step::Jump } else { Step::Nothing },
        _ => {
            let is_past = speed.is_some_and(|speed| (speed > 1.0) == (away > 0.0));
            // Every change of speed costs the player a moment, so one speed is kept until the film is in step.
            let wanted = if is_past || away.abs() < TIGHT {
                None
            } else if away.abs() > FAR {
                Some(1.0 - RUSH.copysign(away))
            } else if away.abs() > LOOSE {
                speed.or(Some(1.0 - HURRY.copysign(away)))
            } else {
                speed
            };
            if wanted == speed { Step::Nothing } else { Step::Speed(wanted.unwrap_or(1.0)) }
        }
    }
}

/// In a party the room decides. Returns true when the engine is not to hear of this command.
pub fn takes(app: &AppHandle, command: &Command) -> bool {
    let share = &app.state::<Together>().share;
    let Some(film) = app.state::<Player>().film() else { return false };
    let view = share.view();
    let Some(party) = view.party.filter(|party| party.stage == PartyStage::In && party.film.as_ref().is_some_and(|f| f.id == film.id)) else { return false };
    let (playing, position) = share.target().map_or((false, 0.0), |target| (party.order.playing, target.position));
    match command {
        // Before the start there is only one way to begin, and it is not the space bar.
        _ if !party.order.started => matches!(command, Command::Play | Command::Pause | Command::Toggle | Command::Seek { .. } | Command::Speed { .. }),
        Command::Play => share.control(true, position) == (),
        Command::Pause => share.control(false, position) == (),
        Command::Toggle => share.control(!playing, position) == (),
        Command::Seek { position, .. } => share.control(playing, *position) == (),
        // Everybody watches at the same speed.
        Command::Speed { .. } => true,
        _ => false,
    }
}

/// The player closed this film.
pub fn left(app: &AppHandle, film: &Film) {
    if player::is_arriving(film) {
        app.state::<Together>().share.closed(&film.id);
    }
}

fn door(app: &AppHandle) -> Share {
    app.state::<Together>().share.clone()
}

/// Keeps the name for the next time.
fn keep_name(app: &AppHandle, name: &str) {
    let patch = SettingsPatch { name: Some(name.to_owned()), ..Default::default() };
    if let Err(error) = app.state::<Player>().store().set_settings(&patch) {
        eprintln!("the name was not kept: {error}");
    }
}

/// What a friend needs to know about a film, and what its lighter copies are made from. Reads it, so it blocks.
fn card(app: &AppHandle, path: &Path) -> Result<(FilmCard, Vec<Beside>, Option<Inside>), String> {
    let film = identify(path).map_err(|e| e.to_string())?;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let probe = engine::probe(&film.path)?;
    let inside = inside(app, &film, path, &probe);
    let file = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let beside = subtitles_beside(path).into_iter().filter_map(|subtitle| {
        let path = PathBuf::from(subtitle.path);
        let is_small = std::fs::metadata(&path).is_ok_and(|file| file.len() <= LARGEST_SUBTITLE);
        let bytes = std::fs::read(&path).ok().filter(|_| is_small)?;
        Some(Beside { name: path.file_name()?.to_string_lossy().into_owned(), bytes })
    });
    let beside = beside.take(5).collect();
    let film = FilmCard { id: film.id, title: film.title, subtitle: film.subtitle, file, size, duration: probe.duration };
    Ok((film, beside, inside))
}

/// None when no lighter copies can be made from this film.
fn inside(app: &AppHandle, film: &Film, path: &Path, probe: &Probe) -> Option<Inside> {
    let picture = probe.picture.as_ref()?;
    // The colours of this profile mean nothing without the Dolby Vision data, and that does not survive.
    if picture.dolby_vision_profile.as_deref().is_some_and(|profile| profile.starts_with('5')) {
        return None;
    }
    // The friends hear what the host would hear.
    let player = app.state::<Player>();
    let store = player.store();
    let tracks = choose_tracks(probe, &[], &store.settings().unwrap_or_default(), &store.saved(&film.id).unwrap_or_default());
    let sound = tracks.audio_id.and_then(|id| probe.audio.iter().position(|track| track.id == id))?;
    let source = Source { path: path.to_path_buf(), sound, width: picture.width, is_hdr: picture.source != DynamicRange::Sdr };
    let words = probe.subtitles.iter().enumerate().filter(|(_, track)| track.kind == SubtitleKind::Text);
    let words = words.map(|(at, track)| (at, words_for(track), matches!(track.codec.as_str(), "ass" | "ssa"))).collect();
    Some(Inside { source, words })
}

/// The words in a subtitle file's name that say what it is.
fn words_for(track: &SubtitleTrack) -> String {
    let language = track.language.as_deref().filter(|code| code.chars().all(|c| c.is_ascii_alphabetic())).unwrap_or("und");
    let kind = if track.is_forced { ".forced" } else if track.is_hearing_impaired { ".sdh" } else { "" };
    format!("{language}{kind}")
}

fn said<T: Serialize>(name: &str, result: Result<T, impl ToString>) -> Answer<T> {
    let result = result.map_err(|e| e.to_string());
    log::line("answer", name, &result);
    result
}

/// Friends are fetching something that nobody else has yet.
fn is_needed(view: &View) -> bool {
    view.sending.iter().any(|film| matches!(film.state, SendingState::Needed { .. }))
}

/// The window was told to close. True when friends still need it, and the viewer is asked first.
pub fn holds_open(app: &AppHandle) -> bool {
    let together = app.state::<Together>();
    let holds = *together.closing.lock().unwrap() != Closing::Now && is_needed(&together.share.view());
    if holds {
        log::line("event", "closing", ());
        let _ = app.emit("closing", ());
    }
    holds
}

fn close(app: &AppHandle, how: Closing) {
    *app.state::<Together>().closing.lock().unwrap() = how;
    let Some(window) = app.get_webview_window("main") else { return };
    let _ = if how == Closing::Now { window.close() } else { window.minimize() };
}

#[tauri::command]
pub fn close_now(app: AppHandle) {
    close(&app, Closing::Now);
}

/// Goes on sending from the Dock or the taskbar, and closes by itself afterwards.
#[tauri::command]
pub fn close_when_sent(app: AppHandle) {
    engine::command(&Command::Pause);
    close(&app, Closing::WhenSent);
}

/// The invite in the clipboard, if there is one. Anything else in there is nobody's business.
#[tauri::command]
pub fn copied_invite() -> Option<String> {
    let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
    is_invite(&text).then_some(text)
}

/// The link in the clipboard, if there is one.
#[tauri::command]
pub fn copied_link() -> Option<String> {
    let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
    is_link(&text).then(|| text.trim().to_owned())
}

#[tauri::command]
pub async fn link_look(app: AppHandle, link: String) {
    door(&app).look(&link);
}

#[tauri::command]
pub async fn link_file(app: AppHandle, path: PathBuf) {
    door(&app).look_at_file(&path);
}

/// `chosen` are the numbers of the films, for a torrent with several.
#[tauri::command]
pub async fn link_take(app: AppHandle, chosen: Vec<usize>, keep: bool) {
    door(&app).take_link(&chosen, keep);
}

#[tauri::command]
pub async fn link_drop(app: AppHandle) {
    door(&app).drop_link();
}

#[tauri::command]
pub async fn sharing(app: AppHandle) -> Shown {
    // The next news comes with this computer's own copy, if there is one.
    Shown { view: door(&app).view(), mine: None, link_picture: None }
}

/// Opens a party for the film at this path.
#[tauri::command]
pub async fn party_open(app: AppHandle, path: PathBuf, name: String) -> Answer<()> {
    keep_name(&app, &name);
    let (handle, read) = (app.clone(), path.clone());
    let read = tauri::async_runtime::spawn_blocking(move || card(&handle, &read)).await.map_err(|e| e.to_string())?;
    let (film, beside, inside) = read.inspect_err(|error| log::line("answer", "party_card", error))?;
    said("party_open", door(&app).host(film, path, beside, inside, &name).await)
}

#[tauri::command]
pub async fn party_join(app: AppHandle, invite: String, name: String) -> Answer<()> {
    keep_name(&app, &name);
    said("party_join", door(&app).join(&invite, &name).await)
}

#[tauri::command]
pub fn party_choose(app: AppHandle, wants: Wants, keep: bool) {
    door(&app).choose(wants, keep);
}

#[tauri::command]
pub fn party_admit(app: AppHandle, id: String, yes: bool) {
    door(&app).admit(&id, yes);
}

/// The host starts the film for everybody, where his own player stands.
#[tauri::command]
pub fn party_start(app: AppHandle) {
    let position = player::snapshot(&app).position;
    door(&app).control(true, position);
}

/// Back to the party's film, for somebody who had closed it.
#[tauri::command]
pub async fn party_film(app: AppHandle) -> Answer<()> {
    let (film, from) = door(&app).film_to_open().ok_or("The party is over.")?;
    said("party_film", open(&app, film, from).await)
}

#[tauri::command]
pub fn party_say(app: AppHandle, text: String) {
    door(&app).say(&text);
}

#[tauri::command]
pub fn party_leave(app: AppHandle) {
    door(&app).leave();
    engine::command(&Command::Speed { speed: 1.0 });
}

#[tauri::command]
pub async fn arriving_open(app: AppHandle, id: String) -> Answer<()> {
    let film = door(&app).view().arriving.into_iter().find(|film| film.id == id).ok_or("The film is gone.")?;
    said("arriving_open", open_arriving(&app, id, film.title, film.subtitle, None).await)
}

/// The quality for a film that is watched while it arrives. The player follows by itself.
#[tauri::command]
pub fn arriving_quality(app: AppHandle, id: String, quality: Quality) {
    door(&app).set_quality(&id, quality);
}

#[tauri::command]
pub fn arriving_pause(app: AppHandle, id: String, paused: bool) {
    door(&app).pause(&id, paused);
}

#[tauri::command]
pub async fn arriving_keep(app: AppHandle, id: String) {
    door(&app).keep(&id);
}

#[tauri::command]
pub async fn arriving_remove(app: AppHandle, id: String) {
    door(&app).remove(&id);
}

#[tauri::command]
pub fn sending_pause(app: AppHandle, id: String, paused: bool) {
    door(&app).pause_sending(&id, paused);
}

#[tauri::command]
pub fn sending_stop(app: AppHandle, id: String) {
    door(&app).stop_sending(&id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_follows_the_room() {
        let step = |playing, state, position, speed| next_step(&Target { playing, position: 100.0 }, state, position, 7200.0, true, speed);
        assert_eq!(step(true, PlayState::Paused, 100.0, None), Step::Play);
        assert_eq!(step(false, PlayState::Playing, 100.0, None), Step::Pause);
        assert_eq!(step(false, PlayState::Paused, 90.0, None), Step::Jump);
        assert_eq!(step(true, PlayState::Playing, 100.05, None), Step::Nothing);
        assert_eq!(step(true, PlayState::Playing, 100.3, None), Step::Speed(0.96));
        assert_eq!(step(true, PlayState::Playing, 100.3, Some(0.96)), Step::Nothing);
        assert_eq!(step(true, PlayState::Playing, 100.08, Some(0.96)), Step::Nothing);
        assert_eq!(step(true, PlayState::Playing, 99.92, Some(0.96)), Step::Speed(1.0));
        assert_eq!(step(true, PlayState::Playing, 101.0, None), Step::Speed(0.9));
        assert_eq!(step(true, PlayState::Playing, 101.0, Some(0.96)), Step::Speed(0.9));
        assert_eq!(step(true, PlayState::Playing, 100.3, Some(0.9)), Step::Nothing);
        assert_eq!(step(true, PlayState::Playing, 99.7, None), Step::Speed(1.04));
        assert_eq!(step(true, PlayState::Playing, 100.01, Some(1.04)), Step::Speed(1.0));
        assert_eq!(step(true, PlayState::Playing, 90.0, None), Step::Jump);
        assert_eq!(step(true, PlayState::Waiting, 90.0, None), Step::Nothing);
        assert_eq!(step(true, PlayState::Ended, 7200.0, None), Step::Jump);
        let just_jumped = next_step(&Target { playing: true, position: 100.0 }, PlayState::Playing, 90.0, 7200.0, false, None);
        assert_eq!(just_jumped, Step::Nothing);
    }
}
