//! Films on their way here, and films offered to others. Both are written down, so that a restart loses nothing.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{anyhow, Result};
use iroh::EndpointId;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::film::{clean_name, Pieces};
use crate::wire::{Beside, FilmCard};

/// Hidden, and on the same disk as the library, so that moving in is instant.
pub const FOLDER: &str = ".arriving";
/// What must stay free beside the film.
pub const SPARE: u64 = 5 << 30;

/// A film on its way here.
#[derive(Clone, Serialize, Deserialize)]
pub struct Arrival {
    pub film: FilmCard,
    pub pieces: Pieces,
    pub subtitles: Vec<Beside>,
    /// Everybody who may have pieces. The first is the owner, whose list of fingerprints counts.
    pub friends: Vec<EndpointId>,
    pub from: String,
    /// The address on the web, for a film from a link. Then there are no friends and no fingerprints.
    #[serde(default)]
    pub web: Option<String>,
    /// False while the viewer still looks at what the link leads to.
    #[serde(default = "yes")]
    pub decided: bool,
    /// Into the library when it is whole. Otherwise the viewer is asked.
    pub keep: bool,
    /// To be watched while it arrives, so the start comes first.
    pub watch: bool,
    pub paused: bool,
}

fn yes() -> bool {
    true
}

/// A film others may fetch from here.
#[derive(Clone, Serialize, Deserialize)]
pub struct Offer {
    pub film: FilmCard,
    pub path: PathBuf,
    pub modified: u64,
    pub pieces: Pieces,
    pub friends: Vec<EndpointId>,
    pub finished: Vec<EndpointId>,
    pub paused: bool,
}

impl Offer {
    /// The film is still the one whose fingerprints are listed.
    pub fn is_unchanged(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|now| now.len() == self.pieces.size && modified(&now) == self.modified)
    }
}

pub fn modified(file: &std::fs::Metadata) -> u64 {
    file.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs())
}

/// Written beside and then put in place, so that a crash never leaves half a note.
pub fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let folder = path.parent().ok_or_else(|| anyhow!("no folder"))?;
    std::fs::create_dir_all(folder)?;
    let beside = path.with_extension("new");
    std::fs::write(&beside, serde_json::to_vec(value)?)?;
    File::open(&beside)?.sync_all().ok();
    std::fs::rename(beside, path)?;
    Ok(())
}

pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The name itself, or with a number after it when that one is taken. `ending` is not part of the answer.
pub fn free_name(library: &Path, stem: &str, ending: &str) -> String {
    let names = (1..).map(|n| if n == 1 { stem.to_owned() } else { format!("{stem} ({n})") });
    names.into_iter().find(|name| !library.join(format!("{name}{ending}")).exists()).expect("some number is free")
}

/// Moves a whole film into the library with its subtitles. Nothing that is there is ever written over.
pub fn move_in(film: &Path, library: &Path, arrival: &Arrival) -> Result<PathBuf> {
    let name = clean_name(&arrival.film.file).ok_or_else(|| anyhow!("the film has no usable name"))?;
    let (stem, ending) = name.rsplit_once('.').ok_or_else(|| anyhow!("the film has no usable name"))?;
    let new_stem = free_name(library, stem, &format!(".{ending}"));
    let target = library.join(format!("{new_stem}.{ending}"));
    std::fs::rename(film, &target)?;
    for subtitle in &arrival.subtitles {
        let Some(name) = clean_name(&subtitle.name) else { continue };
        // They belong to the film by the start of their name.
        let Some(rest) = name.strip_prefix(stem) else { continue };
        let path = library.join(format!("{new_stem}{rest}"));
        if !path.exists() {
            std::fs::write(path, &subtitle.bytes)?;
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_moves_in_beside_one_of_the_same_name() {
        let folder = tempfile::tempdir().unwrap();
        let library = folder.path();
        std::fs::write(library.join("Salt.mkv"), "mine").unwrap();
        std::fs::write(library.join("part"), "theirs").unwrap();
        let film = FilmCard { id: "x".into(), title: "Salt".into(), subtitle: None, file: "../Salt.mkv".into(), size: 6, duration: 1.0 };
        let arrival = Arrival {
            film,
            pieces: Pieces { size: 6, piece: 1, hashes: vec![] },
            subtitles: vec![Beside { name: "Salt.en.srt".into(), bytes: b"hi".to_vec() }, Beside { name: "../../other.srt".into(), bytes: vec![] }],
            friends: vec![],
            from: String::new(),
            web: None,
            decided: true,
            keep: true,
            watch: false,
            paused: false,
        };
        let target = move_in(&library.join("part"), library, &arrival).unwrap();
        assert_eq!(target, library.join("Salt (2).mkv"));
        assert_eq!(std::fs::read_to_string(library.join("Salt.mkv")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(library.join("Salt (2).en.srt")).unwrap(), "hi");
        assert!(!library.join("other.srt").exists());
    }
}
