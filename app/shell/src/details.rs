//! Film details: the bridge between `app/online`, the library and the interface.
//! Films of the library are looked up one at a time in the background, while the switch in the settings is on.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use scoutvision_core::{identify, resume_position, subtitles_beside, AudioTrack, Library, LibraryFilm, LibraryFolder, Picture};
use scoutvision_online::details::{Asked, Book, Candidate, Details, Trouble};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::Answer;
use crate::player::Player;
use crate::{engine, library, log};

/// After trouble with the connection or a busy source.
const PAUSE: Duration = Duration::from_secs(5 * 60);

pub struct Lookups {
    book: Book,
    /// A key of the viewer's own for TMDB. A file of its own, so that it is in no list of settings.
    key: PathBuf,
    /// The films of the library, by their path.
    films: Mutex<HashMap<PathBuf, LibraryFilm>>,
    waiting: Mutex<VecDeque<Asked>>,
    has_work: tokio::sync::Notify,
}

/// What the file and the store know about a film. The mirror is FilmPage in contract.ts.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmPage {
    path: PathBuf,
    title: String,
    subtitle: Option<String>,
    is_episode: bool,
    /// A picture from the film, for the background.
    cover: Option<String>,
    size: u64,
    duration: f64,
    /// Where it goes on.
    position: f64,
    picture: Option<Picture>,
    audio: Vec<AudioTrack>,
    /// The languages of its subtitles, those beside the film too.
    subtitles: Vec<Option<String>>,
    /// How often it was watched to its end, and when that was the last time.
    times: usize,
    last: Option<String>,
}

pub fn start(app: &AppHandle, data: &Path) {
    app.manage(Lookups {
        book: Book::new(data.join("details")),
        key: data.join("tmdb-key.txt"),
        films: Mutex::default(),
        waiting: Mutex::default(),
        has_work: tokio::sync::Notify::new(),
    });
    // Checks look things up when they ask for it, and never by themselves.
    if !crate::window::in_background() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { look_up_all(&app).await });
    }
}

fn is_allowed(app: &AppHandle) -> bool {
    app.state::<Player>().store().settings().is_ok_and(|settings| settings.online_details)
}

fn key(app: &AppHandle) -> Option<String> {
    let key = std::fs::read_to_string(&app.state::<Lookups>().key).ok()?;
    Some(key.trim().to_owned()).filter(|key| !key.is_empty())
}

/// Takes in the library as it was just read, and lines up the films nobody has looked up yet.
pub fn take_in(app: &AppHandle, library: &Library) {
    fn collect(folder: &LibraryFolder, films: &mut HashMap<PathBuf, LibraryFilm>) {
        films.extend(folder.films.iter().map(|film| (film.path.clone().into(), film.clone())));
        folder.folders.iter().for_each(|folder| collect(folder, films));
    }
    let lookups = app.state::<Lookups>();
    let mut films = HashMap::new();
    library.folder.iter().for_each(|folder| collect(folder, &mut films));
    // The length has to fit, so a film waits until it was read once.
    let is_due = |asked: &Asked| asked.seconds > 0.0 && asked.is_named_like_a_film() && lookups.book.known(asked) == Details::Unknown;
    let due = films.values().filter(|film| film.ready).map(|film| Asked::of(Path::new(&film.path), film.duration)).filter(is_due).collect();
    *lookups.films.lock().unwrap() = films;
    *lookups.waiting.lock().unwrap() = due;
    lookups.has_work.notify_one();
}

async fn look_up_all(app: &AppHandle) {
    let lookups = app.state::<Lookups>();
    loop {
        let next = lookups.waiting.lock().unwrap().pop_front();
        let Some(asked) = next else {
            lookups.has_work.notified().await;
            continue;
        };
        // Another episode of the same series may have brought the answer meanwhile.
        if !is_allowed(app) || lookups.book.known(&asked) != Details::Unknown {
            continue;
        }
        match lookups.book.look(&asked, key(app).as_deref(), true).await {
            Ok(Details::Found { .. }) => changed(app),
            Ok(_) => {}
            // The library brings it back the next time it is read.
            Err(Trouble::Disk(why)) => eprintln!("the details of a film were not kept: {why}"),
            Err(trouble) => {
                eprintln!("film details have to wait: {trouble}");
                lookups.waiting.lock().unwrap().push_front(asked);
                tokio::time::sleep(PAUSE).await;
            }
        }
    }
}

/// A film page can say more now.
fn changed(app: &AppHandle) {
    log::line("event", "details", ());
    let _ = app.emit("details", ());
}

fn asked(app: &AppHandle, path: &Path) -> Asked {
    let known = app.state::<Lookups>().films.lock().unwrap().get(path).map_or(0.0, |film| film.duration);
    let seconds = if known > 0.0 { known } else { engine::probe(&path.to_string_lossy()).map_or(0.0, |probe| probe.duration) };
    Asked::of(path, seconds)
}

/// Reads the film's file, so it takes a moment. Nothing goes online for this.
#[tauri::command]
pub async fn film_page(app: AppHandle, path: PathBuf) -> Answer<FilmPage> {
    let read = tauri::async_runtime::spawn_blocking(move || read_page(&app, path));
    let page = read.await.map_err(|e| e.to_string())?;
    log::line("answer", "film_page", &page);
    page
}

fn read_page(app: &AppHandle, path: PathBuf) -> Result<FilmPage, String> {
    let film = identify(&path).map_err(|e| e.to_string())?;
    let probe = engine::probe(&film.path)?;
    let beside = subtitles_beside(&path).into_iter().map(|file| file.language);
    let in_library = app.state::<Lookups>().films.lock().unwrap().get(&path).cloned();
    let player = app.state::<Player>();
    let store = player.store();
    let saved = store.saved(&film.id).map_err(|e| e.to_string())?;
    let views = store.history().unwrap_or_default();
    let whole: Vec<_> = views.iter().filter(|view| view.film.id == film.id && view.finished).collect();
    let still = store.still_path(&film.id).ok().flatten().filter(|file| file.is_file());
    Ok(FilmPage {
        is_episode: Asked::of(&path, 0.0).episodes.is_some(),
        cover: in_library.and_then(|film| film.cover).or_else(|| still.map(|file| file.to_string_lossy().into_owned())),
        size: std::fs::metadata(&path).map_or(0, |file| file.len()),
        duration: probe.duration,
        position: resume_position(saved.position, saved.duration),
        picture: probe.picture,
        audio: probe.audio,
        subtitles: probe.subtitles.into_iter().map(|track| track.language).chain(beside).collect(),
        times: whole.len(),
        last: whole.first().map(|view| view.started_at.clone()),
        title: film.title,
        subtitle: film.subtitle,
        path,
    })
}

/// The story and the people. `ask` is false for a video that may be a private one, until the
/// viewer presses the button.
#[tauri::command]
pub async fn film_details(app: AppHandle, path: PathBuf, ask: bool) -> Answer<Details> {
    let asked = asked_off_thread(&app, &path).await?;
    let lookups = app.state::<Lookups>();
    let known = lookups.book.known(&asked);
    let details = if !is_allowed(&app) {
        if known == Details::Unknown { Details::Off } else { known }
    } else if known == Details::Unknown && !ask && !asked.is_named_like_a_film() {
        known
    } else {
        match lookups.book.look(&asked, key(&app).as_deref(), false).await {
            Ok(details) => {
                if known == Details::Unknown {
                    changed(&app);
                }
                details
            }
            Err(trouble) => {
                eprintln!("no film details: {trouble}");
                Details::Offline
            }
        }
    };
    log::line("answer", "film_details", &details);
    Ok(details)
}

async fn asked_off_thread(app: &AppHandle, path: &Path) -> Answer<Asked> {
    let (app, path) = (app.clone(), path.to_owned());
    tauri::async_runtime::spawn_blocking(move || asked(&app, &path)).await.map_err(|e| e.to_string())
}

/// The films or series to choose from, for words the viewer typed.
#[tauri::command]
pub async fn details_search(app: AppHandle, words: String, series: bool) -> Answer<Vec<Candidate>> {
    if !is_allowed(&app) {
        return Err("Stories and cast are switched off.".into());
    }
    let found = app.state::<Lookups>().book.search(&words, series, key(&app).as_deref()).await;
    log::line("answer", "details_search", found.as_ref().map(Vec::len).unwrap_or_default());
    found.map_err(in_words)
}

/// Without an id the film goes without a story, and stays so.
#[tauri::command]
pub async fn details_choose(app: AppHandle, path: PathBuf, id: Option<String>) -> Answer<()> {
    let asked = asked_off_thread(&app, &path).await?;
    let book = &app.state::<Lookups>().book;
    match id {
        Some(_) if !is_allowed(&app) => return Err("Stories and cast are switched off.".into()),
        Some(id) => book.choose(&asked, &id, key(&app).as_deref()).await.map(|_| ()).map_err(in_words)?,
        None => book.remove(&asked).map_err(in_words)?,
    }
    changed(&app);
    Ok(())
}

/// Opens the page the details come from, in the browser.
#[tauri::command]
pub async fn details_source(app: AppHandle, path: PathBuf) -> Answer<()> {
    let asked = asked_off_thread(&app, &path).await?;
    match app.state::<Lookups>().book.known(&asked) {
        Details::Found { link, .. } if link.starts_with("https://") => library::open_with_system(&link),
        _ => Err("There is no page to open.".into()),
    }
}

/// Whether TMDB is asked, with a key of the viewer's own.
#[tauri::command]
pub async fn details_has_key(app: AppHandle) -> bool {
    key(&app).is_some()
}

/// Tries a key and keeps it when it works. An empty one takes the kept one away.
#[tauri::command]
pub async fn details_set_key(app: AppHandle, key: String) -> Answer<()> {
    let lookups = app.state::<Lookups>();
    let key = key.trim();
    if key.is_empty() {
        return match std::fs::remove_file(&lookups.key) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    match lookups.book.takes_key(key).await {
        Ok(true) => std::fs::write(&lookups.key, key).map_err(|e| e.to_string()),
        Ok(false) => Err("TMDB does not know this key. Copy it again, without anything around it.".into()),
        Err(trouble) => Err(in_words(trouble)),
    }
}

fn in_words(trouble: Trouble) -> String {
    eprintln!("no film details: {trouble}");
    match trouble {
        Trouble::Busy => "Too many questions for now. Try again in two minutes.",
        Trouble::Disk(_) => "The answer could not be kept. The disk may be full.",
        _ => "Nobody answered. Check the internet connection.",
    }
    .into()
}
