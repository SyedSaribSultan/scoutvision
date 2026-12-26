//! The library: the folder "Movies & TV" in Downloads, and further folders the viewer added, also on other
//! drives. Makes the first one, watches them all, and makes a cover for every film, one at a time, while nothing plays.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use scoutvision_core::{identify, join_places, read_library, read_places, why_not, Error, Library, LibraryFolder, LibraryProblem, Missing, LIBRARY};
use tauri::{AppHandle, Emitter, Manager};

use crate::player::{self, Player};
use crate::{engine, log};

/// The interface reads the library again at most this often while files keep changing.
const CALM: Duration = Duration::from_secs(1);
/// A file written to this recently may still be on its way.
const SETTLED: Duration = Duration::from_secs(10);
/// How often the app looks whether a drive came or went. No system tells it for every kind of drive.
const DRIVES: Duration = Duration::from_secs(3);

/// The folders being watched, and what watches them.
#[derive(Default)]
struct Watch {
    watcher: Option<RecommendedWatcher>,
    folders: HashSet<PathBuf>,
}

pub struct Shelf {
    /// Movies & TV. Films that arrive go here.
    folder: PathBuf,
    /// The added folders, and whether each was there the last time.
    places: Mutex<Vec<(PathBuf, bool)>>,
    watch: Mutex<Watch>,
    waiting: Mutex<VecDeque<Missing>>,
    has_work: Condvar,
    /// Files that could not even be read this time. Tried again after a restart, or once they change.
    failed: Mutex<HashSet<String>>,
    /// The waits before the interface is told, one of each length at a time.
    telling: Mutex<HashSet<Duration>>,
    is_tidied: AtomicBool,
}

/// SV_LIBRARY points checks somewhere else.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let folder = match std::env::var_os("SV_LIBRARY") {
        Some(folder) => folder.into(),
        // Some Linux desktops never say where it is.
        None => app.path().download_dir().or_else(|_| app.path().home_dir().map(|home| home.join("Downloads")))?.join(LIBRARY),
    };
    let places = app.state::<Player>().store().places().unwrap_or_default();
    app.manage(Shelf {
        folder,
        places: Mutex::new(places.into_iter().map(|place| (place.path, false)).collect()),
        watch: Mutex::default(),
        waiting: Mutex::default(),
        has_work: Condvar::new(),
        failed: Mutex::default(),
        telling: Mutex::default(),
        is_tidied: AtomicBool::new(false),
    });
    let handle = app.clone();
    std::thread::spawn(move || make_covers(&handle));
    let handle = app.clone();
    std::thread::spawn(move || follow_drives(&handle));
    Ok(())
}

/// Reads the whole library, and sets off the covers it lacks. Makes the folder when it is not there.
/// Blocks while macOS asks the viewer whether the app may look into Downloads.
pub fn read(app: &AppHandle) -> Library {
    let shelf = app.state::<Shelf>();
    let known = app.state::<Player>().store().places().unwrap_or_else(|error| {
        eprintln!("the library without its other folders: {error}");
        Vec::new()
    });
    *shelf.places.lock().unwrap() = known.iter().map(|place| (place.path.clone(), place.path.is_dir())).collect();
    let (places, folders) = read_places(known);
    let read = std::fs::create_dir_all(&shelf.folder).map_err(Error::from).and_then(|()| read_library(&shelf.folder));
    let mut folder = match read {
        Ok(folder) => folder,
        Err(error) => {
            eprintln!("the library: {error}");
            let is_denied = matches!(&error, Error::File(e) if e.kind() == std::io::ErrorKind::PermissionDenied);
            let problem = if is_denied { LibraryProblem::Denied } else { LibraryProblem::Other };
            return Library { folder: None, problem: Some(problem), places };
        }
    };
    join_places(&mut folder, folders);
    watch(app, &shelf);
    let missing = {
        let player = app.state::<Player>();
        let store = player.store();
        if !shelf.is_tidied.swap(true, Ordering::Relaxed) {
            store.drop_old_covers(&folder).unwrap_or_else(|error| eprintln!("old covers stay: {error}"));
        }
        let missing = store.fill_library(&mut folder);
        store.remember_places(&folder, &places).unwrap_or_else(|error| eprintln!("the other folders are not remembered: {error}"));
        missing
    };
    match missing {
        Ok(missing) => {
            let failed = shelf.failed.lock().unwrap();
            *shelf.waiting.lock().unwrap() = missing.into_iter().filter(|film| !failed.contains(&film.key)).collect();
            shelf.has_work.notify_one();
        }
        Err(error) => eprintln!("the library without its covers: {error}"),
    }
    Library { folder: Some(folder), problem: None, places }
}

/// Watches every folder that is there. A drive that comes back has to be watched anew.
fn watch(app: &AppHandle, shelf: &Shelf) {
    let there: HashSet<PathBuf> = shelf.roots(true).into_iter().collect();
    let Watch { watcher, folders } = &mut *shelf.watch.lock().unwrap();
    if watcher.is_none() {
        let handle = app.clone();
        let made = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok_and(|event| !event.kind.is_access()) {
                changed(&handle, CALM);
            }
        });
        *watcher = made.inspect_err(|error| eprintln!("the library is not watched: {error}")).ok();
    }
    let Some(watcher) = watcher else { return };
    for gone in folders.difference(&there) {
        // Fails when the system stopped by itself, because the folder is gone.
        let _ = watcher.unwatch(gone);
    }
    folders.retain(|folder| there.contains(folder));
    for new in there {
        if folders.contains(&new) {
            continue;
        }
        match watcher.watch(&new, RecursiveMode::Recursive) {
            Ok(()) => drop(folders.insert(new)),
            Err(error) => eprintln!("{} is not watched: {error}", new.display()),
        }
    }
}

/// Notices an added folder that comes or goes with its drive.
fn follow_drives(app: &AppHandle) {
    let shelf = app.state::<Shelf>();
    loop {
        std::thread::sleep(DRIVES);
        // Asking a drive can take long, so nothing is held meanwhile.
        let known = shelf.places.lock().unwrap().clone();
        let moved: Vec<_> = known.into_iter().filter(|(path, was_there)| path.is_dir() != *was_there).collect();
        if moved.is_empty() {
            continue;
        }
        for (path, is_there) in shelf.places.lock().unwrap().iter_mut() {
            if let Some((_, was_there)) = moved.iter().find(|(other, _)| other == path) {
                *is_there = !was_there;
            }
        }
        changed(app, CALM);
    }
}

impl Shelf {
    /// Movies & TV and every added folder, or only those that are there.
    fn roots(&self, only_there: bool) -> Vec<PathBuf> {
        let places = self.places.lock().unwrap();
        let added = places.iter().filter(|(_, is_there)| *is_there || !only_there).map(|(path, _)| path.clone());
        std::iter::once(self.folder.clone()).chain(added).collect()
    }

    fn holds(&self, path: &Path) -> bool {
        self.roots(false).iter().any(|root| path.starts_with(root))
    }
}

/// Adds a folder to the library. Without a path the viewer picks one.
pub async fn add(app: &AppHandle, path: Option<PathBuf>) -> Result<(), String> {
    let picked = match path {
        Some(path) => Some(path),
        None => player::pick_folder(app).await,
    };
    let Some(path) = picked else { return Ok(()) };
    let handle = app.clone();
    let added = tauri::async_runtime::spawn_blocking(move || {
        let shelf = handle.state::<Shelf>();
        let others: Vec<_> = shelf.roots(false).into_iter().skip(1).collect();
        match why_not(&path, &shelf.folder, others.iter().map(PathBuf::as_path)) {
            Some(why) => Err(why),
            None => handle.state::<Player>().store().add_place(&path).map_err(|e| e.to_string()),
        }
    });
    added.await.map_err(|e| e.to_string())??;
    changed(app, Duration::ZERO);
    Ok(())
}

/// Takes a folder off the library. Its files stay where they are.
pub fn take_off(app: &AppHandle, path: &Path) -> Result<(), String> {
    app.state::<Player>().store().remove_place(path).map_err(|e| e.to_string())?;
    changed(app, Duration::ZERO);
    Ok(())
}

/// Tells the interface to read the library again, after a while. Changes until then are one change.
fn changed(app: &AppHandle, after: Duration) {
    if !app.state::<Shelf>().telling.lock().unwrap().insert(after) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        app.state::<Shelf>().telling.lock().unwrap().remove(&after);
        log::line("event", "library", ());
        let _ = app.emit("library", ());
    });
}

fn make_covers(app: &AppHandle) {
    let shelf = app.state::<Shelf>();
    loop {
        let film = {
            let waiting = shelf.waiting.lock().unwrap();
            let mut waiting = shelf.has_work.wait_while(waiting, |waiting| waiting.is_empty()).unwrap();
            waiting.pop_front()
        };
        let Some(film) = film else { continue };
        // Reading another film would take from the one that plays.
        while app.state::<Player>().film().is_some() {
            std::thread::sleep(CALM);
        }
        if !is_settled(&film.path) {
            changed(app, SETTLED);
            continue;
        }
        match make_cover(app, &film) {
            Ok(()) => log::line("cover", &film.path.to_string_lossy(), ()),
            Err(error) => {
                eprintln!("no cover of {}: {error}", film.path.display());
                // Its drive was pulled out. It gets another try when it is back.
                if !film.path.exists() {
                    continue;
                }
                shelf.failed.lock().unwrap().insert(film.key);
                continue;
            }
        }
        changed(app, CALM);
    }
}

fn make_cover(app: &AppHandle, film: &Missing) -> Result<(), String> {
    let id = identify(&film.path).map_err(|e| e.to_string())?.id;
    let path = film.path.to_string_lossy();
    let duration = engine::probe(&path)?.duration;
    std::fs::create_dir_all(film.cover.parent().unwrap_or(Path::new("/"))).map_err(|e| e.to_string())?;
    // Its length is worth keeping even when it gives no picture.
    if let Err(error) = engine::cover(&path, duration, &film.cover.to_string_lossy()) {
        eprintln!("no picture of {path}: {error}");
    }
    app.state::<Player>().store().covered(film, &id, duration).map_err(|e| e.to_string())
}

fn is_settled(path: &Path) -> bool {
    let changed = std::fs::metadata(path).and_then(|data| data.modified());
    changed.is_ok_and(|time| time.elapsed().map_or(true, |since| since >= SETTLED))
}

/// The same film in the library, found by its content. Only files of the same length are read.
pub fn find(app: &AppHandle, id: &str, size: u64) -> Option<PathBuf> {
    fn look(folder: &LibraryFolder, id: &str, size: u64) -> Option<PathBuf> {
        let is_it = |path: &Path| std::fs::metadata(path).is_ok_and(|file| file.len() == size) && identify(path).is_ok_and(|film| film.id == id);
        let here = folder.films.iter().map(|film| PathBuf::from(&film.path)).find(|path| is_it(path));
        here.or_else(|| folder.folders.iter().find_map(|folder| look(folder, id, size)))
    }
    app.state::<Shelf>().roots(true).iter().find_map(|root| look(&read_library(root).ok()?, id, size))
}

/// Where films that arrive go.
pub fn folder(app: &AppHandle) -> PathBuf {
    app.state::<Shelf>().folder.clone()
}

/// Opens a folder of the library in the system's file manager.
pub fn show(app: &AppHandle, path: Option<PathBuf>) -> Result<(), String> {
    let shelf = app.state::<Shelf>();
    // A folder deleted meanwhile opens the library. One on a drive that is away is worth a word.
    let path = path.filter(|path| shelf.holds(path) && (path.is_dir() || !path.starts_with(&shelf.folder))).unwrap_or_else(|| shelf.folder.clone());
    if !path.is_dir() {
        return Err("The folder is not there now.".into());
    }
    open_with_system(&path.to_string_lossy())
}

/// Marks a film as watched or not. Reads the file, so it blocks.
pub fn mark(app: &AppHandle, path: &Path, is_watched: bool) -> Result<(), String> {
    let film = identify(path).map_err(|e| e.to_string())?;
    let known = app.state::<Player>().store().saved(&film.id).map_or(0.0, |saved| saved.duration);
    let duration = if known > 0.0 { known } else { engine::probe(&film.path)?.duration };
    app.state::<Player>().store().mark(&film, duration, is_watched).map_err(|e| e.to_string())?;
    changed(app, Duration::ZERO);
    Ok(())
}

/// Shows a film of the library, picked out in its folder.
pub fn show_film(app: &AppHandle, path: &Path) -> Result<(), String> {
    if !app.state::<Shelf>().holds(path) || !path.exists() {
        return Err("The film is no longer there.".into());
    }
    if cfg!(target_os = "macos") {
        start_program("open", &["-R".as_ref(), path.as_os_str()])
    } else if cfg!(windows) {
        let mut pick = std::ffi::OsString::from("/select,");
        pick.push(path);
        start_program("explorer", &[&pick])
    } else {
        open_with_system(&path.parent().unwrap_or(path).to_string_lossy())
    }
}

pub fn open_with_system(what: &str) -> Result<(), String> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    start_program(program, &[what.as_ref()])
}

fn start_program(program: &str, arguments: &[&std::ffi::OsStr]) -> Result<(), String> {
    log::line("system", "open", arguments.last().map(|what| what.to_string_lossy()));
    // Checks look at the line above. They must not open windows on someone's screen.
    if crate::window::in_background() {
        return Ok(());
    }
    let mut opened = std::process::Command::new(program).args(arguments).spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || opened.wait());
    Ok(())
}
