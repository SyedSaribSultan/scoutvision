//! Reads the library: one folder, with folders and films in it, as they lie on the disk.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::folder::{is_complete, is_kind, natural_order, stem, VIDEO};
use crate::title::{folder_name, Name};
use crate::{LibraryFilm, LibraryFolder, Result};

/// The name of the library's folder, in the Downloads folder of every system.
pub const LIBRARY: &str = "Movies & TV";

/// Deeper than anyone sorts films. It also ends a folder that links back to itself.
const DEPTH: usize = 8;

/// A film the library has not looked into yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub path: PathBuf,
    /// Recognises the file without reading it.
    pub key: String,
    /// Where its cover goes.
    pub cover: PathBuf,
}

/// Everything in the folder, sorted by name. Fails only when the folder itself cannot be read.
/// Folders without a film are left out, unless they are empty: those wait for their first film.
pub fn read_library(folder: impl AsRef<Path>) -> Result<LibraryFolder> {
    read_root(folder.as_ref(), true)
}

/// An empty folder is only worth showing where films are put on purpose, not on a whole drive.
pub(crate) fn read_root(folder: &Path, keep_empty: bool) -> Result<LibraryFolder> {
    let mut root = read(folder, fs::read_dir(folder)?, 0, keep_empty);
    root.title = title_of(folder);
    root.detail = None;
    Ok(root)
}

/// The folder's own name. A whole drive on Windows has none, and is called by its letter.
pub(crate) fn title_of(folder: &Path) -> String {
    let whole = || folder.to_string_lossy().trim_end_matches(['/', '\\']).to_owned();
    folder.file_name().map_or_else(whole, |name| name.to_string_lossy().into_owned())
}

pub(crate) fn by_name(a: &LibraryFolder, b: &LibraryFolder) -> Ordering {
    natural_order(&a.title, &b.title)
        .then_with(|| natural_order(a.detail.as_deref().unwrap_or(""), b.detail.as_deref().unwrap_or("")))
        .then_with(|| a.path.cmp(&b.path))
}

fn read(folder: &Path, entries: fs::ReadDir, depth: usize, keep_empty: bool) -> LibraryFolder {
    let (mut folders, mut films) = (Vec::new(), Vec::new());
    for entry in entries.flatten() {
        let path = entry.path();
        // Hidden, or the waste bin of a Windows drive.
        if entry.file_name().to_string_lossy().starts_with(['.', '$']) {
            continue;
        }
        if path.is_dir() {
            let Some(inside) = fs::read_dir(&path).ok().filter(|_| depth < DEPTH) else { continue };
            let inner = read(&path, inside, depth + 1, keep_empty);
            if !inner.films.is_empty() || !inner.folders.is_empty() || keep_empty && is_empty(&path) {
                folders.push(inner);
            }
        } else if is_kind(&path, VIDEO) {
            films.push(path);
        }
    }
    folders.sort_by(by_name);
    let films = name_films(films, depth > 0);
    let newest = films.iter().map(|film| film.added).chain(folders.iter().map(|folder| folder.added)).max();
    let (title, detail) = folder_name(folder);
    LibraryFolder {
        path: folder.to_string_lossy().into_owned(),
        title,
        detail,
        added: newest.unwrap_or_else(|| added(folder)),
        folders,
        films,
    }
}

/// The films of one folder in the order the library shows them.
pub(crate) fn in_order(films: Vec<PathBuf>) -> Vec<PathBuf> {
    name_films(films, true).into_iter().map(|film| film.path.into()).collect()
}

/// Names and sorts the films of one folder. In a folder that holds one series, its name on every
/// episode would only be in the way of the episode's own.
fn name_films(films: Vec<PathBuf>, may_shorten: bool) -> Vec<LibraryFilm> {
    let mut films: Vec<_> = films.into_iter().map(|path| (Name::read(&path), path)).collect();
    let one_series = may_shorten
        && films.iter().all(|(name, _)| name.episodes.is_some() && name.series_key() == films[0].0.series_key());
    let one_season = films.iter().all(|(name, _)| name.season == films[0].0.season);
    films.sort_by(|(a, path), (b, other)| {
        let by_episode = || match (a.episodes, b.episodes) {
            (Some(x), Some(y)) => (a.season, x).cmp(&(b.season, y)),
            _ => Ordering::Equal,
        };
        let by_title = natural_order(&a.title, &b.title);
        if one_series { by_episode() } else { by_title.then_with(by_episode) }
            .then_with(|| a.year.cmp(&b.year))
            .then_with(|| natural_order(&stem(path), &stem(other)))
    });
    let film = |(name, path): (Name, PathBuf)| {
        let (title, detail) = match name.episodes {
            Some(episodes) if one_series => {
                let season = name.season.filter(|_| !one_season).map(|season| format!("Season {season}"));
                (episode_name(episodes, name.episode_title.as_deref()), season)
            }
            _ => (name.title.clone(), name.subtitle()),
        };
        LibraryFilm {
            title,
            detail,
            added: added(&path),
            ready: is_complete(&path),
            cover: None,
            duration: 0.0,
            position: 0.0,
            watched: false,
            path: path.to_string_lossy().into_owned(),
        }
    };
    films.into_iter().map(film).collect()
}

/// "4. The Long Night", or "Episode 4" when it has no title.
fn episode_name((first, last): (u32, u32), title: Option<&str>) -> String {
    let numbers = if last == first { first.to_string() } else { format!("{first} to {last}") };
    match title {
        Some(title) => format!("{numbers}. {title}"),
        None if last == first => format!("Episode {numbers}"),
        None => format!("Episodes {numbers}"),
    }
}

/// Changes when the file is renamed or written to, and stays when its folder moves.
pub(crate) fn cover_key(path: &Path) -> Option<String> {
    let data = fs::metadata(path).ok()?;
    let changed = data.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    let mut hash = blake3::Hasher::new();
    hash.update(&data.len().to_le_bytes());
    hash.update(&changed.as_nanos().to_le_bytes());
    hash.update(path.file_name()?.to_string_lossy().as_bytes());
    Some(hash.finalize().to_hex()[..32].to_owned())
}

/// When it came to this folder, as far as the system knows.
fn added(path: &Path) -> u64 {
    let time = fs::metadata(path).and_then(|data| data.created().or_else(|_| data.modified()));
    time.ok().and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs())
}

fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder)
        .is_ok_and(|entries| entries.flatten().all(|entry| entry.file_name().to_string_lossy().starts_with('.')))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{identify, Store};

    fn library(names: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            let path = folder.path().join(LIBRARY).join(name);
            if name.ends_with('/') {
                fs::create_dir_all(path).unwrap();
                continue;
            }
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            // A name that says so starts with zeros, like a download that reserved its space.
            fs::write(&path, if name.contains("unfinished") { "\0".repeat(99) } else { name.repeat(3) }).unwrap();
        }
        folder
    }

    fn lines(folder: &LibraryFolder, indent: usize, into: &mut Vec<String>) {
        let line = |title: &str, detail: &Option<String>, mark: &str| {
            let detail = detail.as_ref().map(|detail| format!(" ({detail})")).unwrap_or_default();
            format!("{}{title}{detail}{mark}", "  ".repeat(indent))
        };
        for inner in &folder.folders {
            into.push(line(&inner.title, &inner.detail, "/"));
            lines(inner, indent + 1, into);
        }
        into.extend(folder.films.iter().map(|film| line(&film.title, &film.detail, if film.ready { "" } else { " ..." })));
    }

    #[test]
    fn folders_and_films_as_they_lie() {
        let place = library(&[
            "Kestrel - Season 01 [2021] 2160p UHD BDRip DV HDR10 x265 [GRP]/Kestrel.S01E02.2160p.mkv",
            "Kestrel - Season 01 [2021] 2160p UHD BDRip DV HDR10 x265 [GRP]/Kestrel.S01E01.First.Light.2160p.mkv",
            "Kestrel - Season 01 [2021] 2160p UHD BDRip DV HDR10 x265 [GRP]/Subs/English.srt",
            "Northbound/Season 10/Northbound S10E01.mkv",
            "Northbound/Season 2/Northbound S02E01-E02.mkv",
            "Northbound/Specials/Northbound S00E01.mkv",
            "Northbound/Specials/Making of.mkv",
            "Mosaic/Phase 1/Iron Gate (2008).mkv",
            "Mosaic/Phase 1/Vale.2011.1080p.mkv",
            "Both seasons/Show 2x01.mkv",
            "Both seasons/Show 1x02.mkv",
            "New folder/",
            "Papers/read me.txt",
            ".hidden/Film.mkv",
            "Film 10.mkv",
            "Film 9.mkv",
            "Kestrel.S02E01.mkv",
            "The unfinished one.mkv",
            "poster.jpg",
        ]);
        let read = read_library(place.path().join(LIBRARY)).unwrap();
        let mut found = Vec::new();
        lines(&read, 0, &mut found);
        let expected = [
            "Both seasons/",
            "  Episode 2 (Season 1)",
            "  Episode 1 (Season 2)",
            "Kestrel (Season 1)/",
            "  1. First Light",
            "  Episode 2",
            "Mosaic/",
            "  Phase 1/",
            "    Iron Gate (2008)",
            "    Vale (2011)",
            "New folder/",
            "Northbound/",
            "  Season 2/",
            "    Episodes 1 to 2",
            "  Season 10/",
            "    Episode 1",
            "  Specials/",
            "    Making of",
            "    Northbound (Season 0, episode 1)",
            "Film 9",
            "Film 10",
            "Kestrel (Season 2, episode 1)",
            "The unfinished one ...",
        ];
        assert_eq!(found, expected);
        assert_eq!(read.title, LIBRARY);
        assert!(read_library(place.path().join("nothing")).is_err());
    }

    #[test]
    fn covers_and_places() {
        let place = library(&["Show/Show S01E01.mkv", "Show/Show S01E02.mkv", "Film.mkv", "unfinished.mkv"]);
        let store = Store::open(place.path().join("data/store.sqlite")).unwrap();
        let folder = place.path().join(LIBRARY);
        let fill = || {
            let mut library = read_library(&folder).unwrap();
            let missing = store.fill_library(&mut library).unwrap();
            (library, missing)
        };

        // Every folder's first film comes before any second. A download is left alone.
        let (_, missing) = fill();
        let names: Vec<_> = missing.iter().map(|film| stem(&film.path)).collect();
        assert_eq!(names, ["Film", "Show S01E01", "Show S01E02"]);

        // Watched elsewhere before it was moved here.
        let mut film = identify(&missing[0].path).unwrap();
        film.path = "/gone/Film.mkv".into();
        store.opened(&film).unwrap();
        store.save_position(&film.id, 3000.0, 6000.0).unwrap();
        assert!(store.recent().unwrap().is_empty());
        fs::create_dir_all(missing[0].cover.parent().unwrap()).unwrap();
        fs::write(&missing[0].cover, "picture").unwrap();
        store.covered(&missing[0], &film.id, 5999.0).unwrap();
        // A film that gives no picture is not tried again.
        store.covered(&missing[1], "another", 1800.0).unwrap();

        let (library, missing) = fill();
        assert_eq!(missing.len(), 1);
        let film = &library.films[0];
        assert_eq!((film.position, film.duration, film.watched), (2997.0, 6000.0, false));
        assert!(film.cover.is_some());
        assert_eq!(library.folders[0].films[0].duration, 1800.0);
        assert_eq!(store.recent().unwrap().len(), 1, "its new path makes it recent again");

        // Finished, known by its path alone.
        let episode = identify(folder.join("Show/Show S01E02.mkv")).unwrap();
        store.opened(&episode).unwrap();
        store.save_position(&episode.id, 1800.0, 1800.0).unwrap();
        let (library, _) = fill();
        assert!(library.folders[0].films[1].watched);

        fs::remove_file(folder.join("Film.mkv")).unwrap();
        let (library, _) = fill();
        store.drop_old_covers(&library).unwrap();
        assert!(!fs::exists(film.cover.as_ref().unwrap()).unwrap());
    }
}
