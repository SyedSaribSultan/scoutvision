//! Further folders of the library, also on other drives. A folder whose drive is away stays, with
//! everything that was in it the last time.

use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf, Prefix};

use crate::library::{by_name, read_root, title_of};
use crate::{LibraryFolder, LibraryPlace, LibraryPlaceState};

/// A folder the viewer added, as the store keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub path: PathBuf,
    /// What was in it when it could last be read.
    pub seen: Option<LibraryFolder>,
}

/// Reads every added folder that is there. One that is away gives what was last seen in it.
pub fn read_places(places: Vec<Place>) -> (Vec<LibraryPlace>, Vec<LibraryFolder>) {
    places.into_iter().map(read_place).unzip()
}

fn read_place(place: Place) -> (LibraryPlace, LibraryFolder) {
    let read = read_root(&place.path, false);
    let state = match &read {
        // A drive pulled out while it was read leaves half a folder.
        Ok(_) if place.path.is_dir() => LibraryPlaceState::Here,
        Err(crate::Error::File(error)) if error.kind() == ErrorKind::PermissionDenied => LibraryPlaceState::Denied,
        _ => LibraryPlaceState::Away,
    };
    let path = place.path.to_string_lossy().into_owned();
    let title = title_of(&place.path);
    let nothing = || LibraryFolder { path: path.clone(), title: title.clone(), detail: None, added: 0, folders: Vec::new(), films: Vec::new() };
    let folder = read.ok().filter(|_| state == LibraryPlaceState::Here).or(place.seen).unwrap_or_else(nothing);
    (LibraryPlace { path, title, drive: drive_of(&place.path), state }, folder)
}

/// Puts the added folders among the library's own, by name.
pub fn join_places(library: &mut LibraryFolder, folders: Vec<LibraryFolder>) {
    library.folders.extend(folders);
    library.folders.sort_by(by_name);
}

/// Why this folder cannot be added, fit to show. Every film should be in the library only once.
pub fn why_not<'a>(new: &Path, library: &Path, places: impl IntoIterator<Item = &'a Path>) -> Option<String> {
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let title = title_of(new);
    if !new.is_dir() {
        return Some(format!("“{title}” is not a folder that can be read."));
    }
    let new = real(new);
    if new.starts_with(real(library)) {
        return Some(format!("“{title}” is in your library already."));
    }
    if real(library).starts_with(&new) {
        return Some(format!("“{title}” holds {}, which is in your library already. Choose a folder beside it.", title_of(library)));
    }
    places.into_iter().find_map(|place| {
        let old = real(place);
        if new.starts_with(&old) {
            Some(format!("“{title}” is in your library already."))
        } else if old.starts_with(&new) {
            Some(format!("“{title}” holds “{}”, which is in your library already. Take that off first.", title_of(place)))
        } else {
            None
        }
    })
}

/// The drive a folder is on, when it is one that can be away: "Red Drive", or "E:" on Windows.
fn drive_of(path: &Path) -> Option<String> {
    let mut parts = path.components();
    match parts.next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => (!letter.eq_ignore_ascii_case(&b'C')).then(|| format!("{}:", letter as char)),
            Prefix::UNC(_, share) | Prefix::VerbatimUNC(_, share) => Some(share.to_string_lossy().into_owned()),
            _ => None,
        },
        Component::RootDir => {
            let names: Vec<_> = parts.map(|part| part.as_os_str().to_string_lossy()).collect();
            let names: Vec<&str> = names.iter().map(|name| &**name).collect();
            // A Mac, then the places Linux desktops use. `/media/you` is the viewer's own part of them.
            match names[..] {
                ["Volumes", drive, ..] | ["run", "media", _, drive, ..] | ["media", _, drive, ..] | ["mnt", drive, ..] => Some(drive.to_owned()),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{identify, read_library, Store};

    fn write(path: PathBuf) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, path.to_string_lossy().repeat(3)).unwrap();
        path
    }

    /// The library as the shell reads it.
    fn read(store: &Store, library: &Path) -> (LibraryFolder, Vec<LibraryPlace>, usize) {
        let mut folder = read_library(library).unwrap();
        let (places, folders) = read_places(store.places().unwrap());
        join_places(&mut folder, folders);
        store.drop_old_covers(&folder).unwrap();
        let missing = store.fill_library(&mut folder).unwrap();
        store.remember_places(&folder, &places).unwrap();
        (folder, places, missing.len())
    }

    #[test]
    fn a_drive_goes_and_comes_back() {
        let all = tempfile::tempdir().unwrap();
        let (library, drive) = (all.path().join("Movies & TV"), all.path().join("Red Drive"));
        write(library.join("Zebra/Zebra.mkv"));
        let film = write(drive.join("Films/Salt Country (2021).mkv"));
        fs::create_dir_all(drive.join("Films/Papers")).unwrap();
        write(drive.join("Films/$RECYCLE.BIN/Old.mkv"));
        let store = Store::open(all.path().join("data/store.sqlite")).unwrap();
        store.add_place(&drive.join("Films")).unwrap();
        store.add_place(&drive.join("Films")).unwrap();

        // Its cover and its place are made as for any other film.
        let mut folder = read_library(&library).unwrap();
        join_places(&mut folder, read_places(store.places().unwrap()).1);
        let missing = store.fill_library(&mut folder).unwrap();
        let salt = missing.iter().find(|missing| missing.path == film).unwrap();
        fs::create_dir_all(salt.cover.parent().unwrap()).unwrap();
        fs::write(&salt.cover, "picture").unwrap();
        let known = identify(&film).unwrap();
        store.covered(salt, &known.id, 6000.0).unwrap();
        store.opened(&known).unwrap();
        store.save_position(&known.id, 3000.0, 6000.0).unwrap();

        let (before, places, _) = read(&store, &library);
        assert_eq!(before.folders.iter().map(|folder| folder.title.as_str()).collect::<Vec<_>>(), ["Films", "Zebra"]);
        assert_eq!((places.len(), places[0].state), (1, LibraryPlaceState::Here));
        assert!(before.folders[0].folders.is_empty(), "only folders with films, and no waste bin");
        assert!(before.folders[0].films[0].cover.is_some());

        fs::rename(&drive, all.path().join("unplugged")).unwrap();
        for _ in 0..2 {
            let (away, places, missing) = read(&store, &library);
            assert_eq!(places[0].state, LibraryPlaceState::Away);
            assert_eq!(away, before, "everything stays, the cover and the place too");
            assert_eq!(missing, 1, "only the film that is there wants a cover");
        }
        assert!(store.recent().unwrap().is_empty());

        fs::rename(all.path().join("unplugged"), &drive).unwrap();
        let (back, places, _) = read(&store, &library);
        assert_eq!(places[0].state, LibraryPlaceState::Here);
        assert_eq!(back, before);
        assert_eq!(store.recent().unwrap().len(), 1);

        store.remove_place(&drive.join("Films")).unwrap();
        let (after, places, _) = read(&store, &library);
        assert_eq!((after.folders.len(), places.len()), (1, 0));
        assert!(film.exists(), "the files are never touched");
    }

    #[test]
    fn a_folder_never_read_before() {
        let all = tempfile::tempdir().unwrap();
        let (places, folders) = read_places(vec![Place { path: all.path().join("Films"), seen: None }]);
        assert_eq!((places[0].state, folders[0].title.as_str()), (LibraryPlaceState::Away, "Films"));
    }

    #[test]
    fn every_film_only_once() {
        let all = tempfile::tempdir().unwrap();
        let at = |name: &str| all.path().join(name);
        for name in ["Movies & TV/Show", "Films/Old", "Films 2"] {
            fs::create_dir_all(at(name)).unwrap();
        }
        let places = [at("Films")];
        let why = |new: PathBuf| why_not(&new, &at("Movies & TV"), places.iter().map(PathBuf::as_path)).unwrap_or_default();
        assert_eq!(why(at("Films 2")), "");
        assert_eq!(why(at("Films")), "“Films” is in your library already.");
        assert_eq!(why(at("Films/Old")), "“Old” is in your library already.");
        assert_eq!(why(at("Movies & TV/Show")), "“Show” is in your library already.");
        assert!(why(all.path().into()).contains("holds Movies & TV"));
        assert!(why(at("nothing")).contains("not a folder"));
        let inner = [at("Films/Old")];
        assert!(why_not(&at("Films"), &at("Movies & TV"), inner.iter().map(PathBuf::as_path)).unwrap().contains("Take that off first"));
    }

    #[test]
    fn drives() {
        assert_eq!(drive_of(Path::new("/Volumes/Red Drive/Films")).as_deref(), Some("Red Drive"));
        assert_eq!(drive_of(Path::new("/Users/you/Films")), None);
        assert_eq!(drive_of(Path::new("/media/you/Red Drive/Films")).as_deref(), Some("Red Drive"));
        assert_eq!(drive_of(Path::new("/run/media/you/Red Drive")).as_deref(), Some("Red Drive"));
        assert_eq!(drive_of(Path::new("/mnt/nas/Films")).as_deref(), Some("nas"));
        assert_eq!(drive_of(Path::new("/home/you/Films")), None);
        #[cfg(windows)]
        assert_eq!((drive_of(Path::new("E:\\Films")).as_deref(), drive_of(Path::new("C:\\Films"))), (Some("E:"), None));
    }
}
