//! A film as pieces: how it is cut, the fingerprint of every piece, and a file that fills up in any order.

use std::fs::File;
use std::io::Result;
use std::path::Path;

use blake3::Hash;
use serde::{Deserialize, Serialize};

const MB: u64 = 1 << 20;

/// How a film is cut. Small films get small pieces, so that friends have something to pass on early.
pub fn piece_size(size: u64) -> u64 {
    if size < 4 << 30 { MB } else { 4 * MB }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pieces {
    pub size: u64,
    pub piece: u64,
    /// Empty for a film from the web.
    pub hashes: Vec<Hash>,
}

impl Pieces {
    /// Reads the whole film. `progress` hears how much is done, and stops it by saying false.
    pub fn of(file: &File, progress: impl Fn(f64) -> bool) -> Result<Option<Self>> {
        let size = file.metadata()?.len();
        let mut pieces = Self { size, piece: piece_size(size), hashes: vec![] };
        let mut bytes = vec![];
        for index in 0..pieces.count() {
            bytes.resize(pieces.length(index), 0);
            read_at(file, &mut bytes, index as u64 * pieces.piece)?;
            pieces.hashes.push(fingerprint(&bytes));
            if !progress((index + 1) as f64 / pieces.count() as f64) {
                return Ok(None);
            }
        }
        Ok(Some(pieces))
    }

    pub fn count(&self) -> usize {
        self.size.div_ceil(self.piece) as usize
    }

    pub fn length(&self, index: usize) -> usize {
        (self.size - index as u64 * self.piece).min(self.piece) as usize
    }

    /// A list from another computer may be broken, or made to do harm.
    pub fn is_sound(&self, size: u64) -> bool {
        self.size == size && size > 0 && self.piece == piece_size(size) && self.hashes.len() == self.count()
    }
}

pub fn fingerprint(bytes: &[u8]) -> Hash {
    blake3::Hasher::new().update_rayon(bytes).finalize()
}

#[cfg(unix)]
pub fn read_at(file: &File, bytes: &mut [u8], at: u64) -> Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, bytes, at)
}

#[cfg(unix)]
pub fn write_at(file: &File, bytes: &[u8], at: u64) -> Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, bytes, at)
}

#[cfg(windows)]
pub fn read_at(file: &File, mut bytes: &mut [u8], mut at: u64) -> Result<()> {
    while !bytes.is_empty() {
        let read = std::os::windows::fs::FileExt::seek_read(file, bytes, at)?;
        if read == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        bytes = &mut bytes[read..];
        at += read as u64;
    }
    Ok(())
}

#[cfg(windows)]
pub fn write_at(file: &File, mut bytes: &[u8], mut at: u64) -> Result<()> {
    while !bytes.is_empty() {
        let written = std::os::windows::fs::FileExt::seek_write(file, bytes, at)?;
        bytes = &bytes[written..];
        at += written as u64;
    }
    Ok(())
}

/// Opens the file a film arrives in, at its full length but without taking that room yet.
pub fn arriving_file(path: &Path, size: u64) -> Result<File> {
    let file = File::options().read(true).write(true).create(true).truncate(false).open(path)?;
    #[cfg(windows)]
    make_sparse(&file);
    file.set_len(size)?;
    Ok(file)
}

/// Without this Windows fills everything before a late piece with zeros first, which can take minutes.
#[cfg(windows)]
fn make_sparse(file: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::{Ioctl::FSCTL_SET_SPARSE, IO::DeviceIoControl};
    let mut returned = 0;
    let null = std::ptr::null_mut();
    unsafe { DeviceIoControl(file.as_raw_handle() as _, FSCTL_SET_SPARSE, null, 0, null, 0, &mut returned, null as _) };
}

/// Which pieces are here, one bit each.
pub fn pack(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8).map(|eight| eight.iter().enumerate().fold(0, |byte, (at, bit)| byte | (*bit as u8) << at)).collect()
}

/// The other way round. Bits that are missing count as not here.
pub fn unpack(bytes: &[u8], count: usize) -> Vec<bool> {
    (0..count).map(|at| bytes.get(at / 8).is_some_and(|byte| byte >> (at % 8) & 1 == 1)).collect()
}

/// A name from another computer, made harmless. Only the last part counts, and nothing a system forbids stays in it.
pub fn clean_name(name: &str) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next()?;
    let clean: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { ' ' } else { c }).collect();
    let clean = clean.trim().trim_matches('.').trim();
    let stem = clean.split('.').next()?.trim().to_ascii_uppercase();
    let is_device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    // 255 bytes is the most a file name may have. Its ending has to stay.
    (!clean.is_empty() && !is_device && clean.len() <= 240).then(|| clean.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_leave_the_folder() {
        assert_eq!(clean_name("../../etc/passwd.mkv").as_deref(), Some("passwd.mkv"));
        assert_eq!(clean_name("C:\\Windows\\film.mkv").as_deref(), Some("film.mkv"));
        assert_eq!(clean_name(".hidden.mkv").as_deref(), Some("hidden.mkv"));
        assert_eq!(clean_name("Just suppose...?.mkv").as_deref(), Some("Just suppose... .mkv"));
        for bad in ["", "..", "/", "nul.mkv", "COM1.mkv", "a/.."] {
            assert_eq!(clean_name(bad), None, "{bad}");
        }
    }

    #[test]
    fn bits_come_back() {
        let bits: Vec<bool> = (0..21).map(|i| i % 3 == 0).collect();
        assert_eq!(unpack(&pack(&bits), 21), bits);
        assert_eq!(unpack(&[1], 10).iter().filter(|x| **x).count(), 1);
    }

    #[test]
    fn a_film_is_cut_and_checked() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("film");
        std::fs::write(&path, vec![7; (2 * MB + 5) as usize]).unwrap();
        let pieces = Pieces::of(&File::open(&path).unwrap(), |_| true).unwrap().unwrap();
        assert_eq!((pieces.count(), pieces.length(0), pieces.length(2)), (3, MB as usize, 5));
        assert!(pieces.is_sound(2 * MB + 5) && !pieces.is_sound(2 * MB));
        assert_eq!(Pieces::of(&File::open(&path).unwrap(), |_| false).unwrap(), None);
    }
}
