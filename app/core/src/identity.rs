//! Recognises a film by what is in the file.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::title::Name;
use crate::{Film, Result};

const SAMPLE: u64 = 256 * 1024;

/// Recognises a film by its content, and makes a readable title from its name.
/// Reads at most 768 KB, whatever the size of the film.
pub fn identify(path: impl AsRef<Path>) -> Result<Film> {
    let path = path.as_ref();
    let name = Name::read(path);
    Ok(Film {
        id: content_id(path)?,
        path: path.to_string_lossy().into_owned(),
        subtitle: name.subtitle(),
        title: name.title,
    })
}

/// Title and second line of a film that is only a name so far.
pub fn named(file: &str) -> (String, Option<String>) {
    let name = Name::read(Path::new(file));
    let subtitle = name.subtitle();
    (name.title, subtitle)
}

/// The parts of a film of this size that say which one it is, as where they start and how long they are:
/// the start, the middle and the end. A small file is read whole.
pub fn samples(size: u64) -> [(u64, u64); 3] {
    let starts = if size <= 3 * SAMPLE { [0, SAMPLE, 2 * SAMPLE] } else { [0, (size - SAMPLE) / 2, size - SAMPLE] };
    starts.map(|start| (start, SAMPLE.min(size.saturating_sub(start))))
}

/// The id of a film, from its size and those parts.
pub fn id_of(size: u64, samples: &[Vec<u8>]) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(&size.to_le_bytes());
    samples.iter().for_each(|sample| {
        hash.update(sample);
    });
    hash.finalize().to_hex()[..32].to_owned()
}

fn content_id(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut parts = Vec::with_capacity(3);
    for (start, length) in samples(size) {
        let mut part = Vec::with_capacity(length as usize);
        file.seek(SeekFrom::Start(start))?;
        file.by_ref().take(length).read_to_end(&mut part)?;
        parts.push(part);
    }
    Ok(id_of(size, &parts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_rename_or_a_move_keeps_the_id() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("Old.Name.2020.mkv");
        fs::write(&old, vec![7; 2_000_000]).unwrap();
        let before = identify(&old).unwrap();
        let new = folder.path().join("elsewhere/New.Name.2020.mkv");
        fs::create_dir(new.parent().unwrap()).unwrap();
        fs::rename(&old, &new).unwrap();
        let after = identify(&new).unwrap();
        assert_eq!(before.id, after.id);
        assert_eq!(after.title, "New Name");
    }

    #[test]
    fn different_content_gives_a_different_id() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("film.mkv");
        let mut ids = std::collections::HashSet::new();
        let size = 2_000_000;
        // The same size with one byte changed at the start, the middle and the end, then other sizes.
        for changed in [None, Some(0), Some(size / 2), Some(size - 1)] {
            let mut bytes = vec![7u8; size];
            if let Some(at) = changed {
                bytes[at] = 8;
            }
            fs::write(&path, bytes).unwrap();
            assert!(ids.insert(identify(&path).unwrap().id));
        }
        for size in [0, 1, 300_000, 600_000, 2_000_001] {
            fs::write(&path, vec![7u8; size]).unwrap();
            assert!(ids.insert(identify(&path).unwrap().id));
        }
    }

    #[test]
    fn an_80_gb_file_is_quick() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("film.mkv");
        // Sparse: it takes no room on the disk.
        File::create(&path).unwrap().set_len(80_000_000_000).unwrap();
        let start = std::time::Instant::now();
        identify(&path).unwrap();
        assert!(start.elapsed().as_millis() < 500);
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let error = identify("/nowhere/film.mkv").unwrap_err();
        assert_eq!(error.to_string(), "The file is not there.");
    }
}
