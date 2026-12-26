//! Makes lighter copies of a film while it is being watched, with the small ffmpeg of app/maker. The film is read once,
//! and every quality comes out of that one pass in parts of 4 seconds that begin at the same moments.
//! ffmpeg writes to local sockets. When nobody reads them it waits, and that is how it rests.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{anyhow, bail, Result};
use tokio::io::{AsyncReadExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;

use crate::wire::{Beside, Rung, PART};

/// Lines, width, kilobits a second, the most in a busy scene, and for the sound. The lightest first.
const LADDER: [(u32, u32, u32, u32, u32); 5] =
    [(240, 426, 130, 200, 48), (360, 640, 370, 600, 64), (480, 854, 900, 1400, 96), (720, 1280, 2300, 3500, 160), (1080, 1920, 5000, 7500, 160)];
/// One box of a part is never larger than this.
const LARGEST: u64 = 64 << 20;

/// What the maker has to know about the film.
#[derive(Clone, Debug)]
pub struct Source {
    pub path: PathBuf,
    /// The sound track the friends get, counted from 0.
    pub sound: usize,
    pub width: u32,
    pub is_hdr: bool,
}

/// The qualities worth making: smaller than the film, and lighter by a good bit.
pub fn ladder(width: u32, kilobits: f64) -> Vec<Rung> {
    LADDER.iter().filter(|(_, w, rate, _, sound)| *w <= width && ((rate + sound) as f64) < kilobits * 0.7)
        .map(|(lines, _, rate, _, sound)| Rung { lines: *lines, kilobits: rate + sound }).collect()
}

/// How the pictures are read and written. The first that works on this computer is kept.
pub struct Way {
    read: &'static [&'static str],
    /// The scaler, and what comes after it.
    scale: &'static str,
    format: Option<&'static str>,
    write: &'static [&'static str],
}

#[cfg(target_os = "macos")]
pub fn ways(_is_hdr: bool) -> Vec<Way> {
    vec![
        // Everything stays on the video chip, in 8 or 10 bits, as the film has them.
        Way { read: &["-hwaccel", "videotoolbox", "-hwaccel_output_format", "videotoolbox_vld"], scale: "scale_vt", format: None, write: &["-c:v", "hevc_videotoolbox", "-tag:v", "hev1"] },
        // A film this chip cannot read, such as an old one or AV1. Or the chip is busy, and the processor writes as well.
        Way { read: &[], scale: "scale", format: Some("p010le"), write: &["-c:v", "hevc_videotoolbox", "-allow_sw", "1", "-tag:v", "hev1"] },
    ]
}

#[cfg(target_os = "linux")]
pub fn ways(is_hdr: bool) -> Vec<Way> {
    // Intel and AMD: everything stays on the video chip, in 8 or 10 bits, as the film has them.
    const CHIP: &[&str] = &["-hwaccel", "vaapi", "-hwaccel_output_format", "vaapi"];
    const NVIDIA: &[&str] = &["-hwaccel", "cuda"];
    let nvidia = |write| Way { read: NVIDIA, scale: "scale", format: Some(if is_hdr { "p010le" } else { "nv12" }), write };
    let mut ways = vec![
        Way { read: CHIP, scale: "scale_vaapi", format: None, write: &["-c:v", "hevc_vaapi", "-rc_mode", "VBR", "-tag:v", "hev1"] },
        nvidia(&["-c:v", "hevc_nvenc", "-preset", "p3", "-rc", "vbr", "-tag:v", "hev1"]),
    ];
    if !is_hdr {
        ways.push(Way { read: CHIP, scale: "scale_vaapi", format: None, write: &["-c:v", "h264_vaapi", "-rc_mode", "VBR"] });
        ways.push(nvidia(&["-c:v", "h264_nvenc", "-preset", "p3", "-rc", "vbr"]));
    }
    ways
}

#[cfg(windows)]
pub fn ways(is_hdr: bool) -> Vec<Way> {
    const READ: &[&str] = &["-hwaccel", "d3d11va"];
    let hevc = |write| Way { read: READ, scale: "scale", format: Some(if is_hdr { "p010le" } else { "nv12" }), write };
    let mut ways = vec![
        hevc(&["-c:v", "hevc_nvenc", "-preset", "p3", "-rc", "vbr", "-tag:v", "hev1"]),
        hevc(&["-c:v", "hevc_amf", "-usage", "transcoding", "-quality", "speed", "-rc", "vbr_peak", "-tag:v", "hev1"]),
        hevc(&["-c:v", "hevc_mf", "-hw_encoding", "1", "-rate_control", "pc_vbr", "-tag:v", "hev1"]),
    ];
    if !is_hdr {
        // Older chips, and at the very end the processor alone.
        let h264 = |write| Way { read: READ, scale: "scale", format: Some("nv12"), write };
        ways.push(h264(&["-c:v", "h264_nvenc", "-preset", "p3", "-rc", "vbr"]));
        ways.push(h264(&["-c:v", "h264_amf", "-usage", "transcoding", "-quality", "speed", "-rc", "vbr_peak"]));
        ways.push(h264(&["-c:v", "h264_mf", "-hw_encoding", "1", "-rate_control", "pc_vbr"]));
        ways.push(h264(&["-c:v", "h264_mf", "-rate_control", "pc_vbr"]));
    }
    ways
}

fn quiet(tool: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(tool);
    // The film on this computer comes first.
    #[cfg(unix)]
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut command, || {
            libc::nice(10);
            Ok(())
        });
    }
    #[cfg(windows)]
    {
        const NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL: u32 = 0x0000_4000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW | BELOW_NORMAL);
    }
    let mut command = Command::from(command);
    command.args(["-hide_banner", "-nostdin", "-nostats", "-loglevel", "error", "-y"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    command
}

/// Makes the parts from `from` up to but not including `to`. Every whole part goes to `keep`, which may take its time.
pub async fn make<K, F>(tool: &Path, way: &Way, source: &Source, rungs: &[Rung], from: u32, to: u32, keep: K) -> Result<()>
where
    K: Fn(usize, u32, Vec<u8>) -> F + Clone + Send + Sync + 'static,
    F: std::future::Future<Output = ()> + Send,
{
    let mut command = quiet(tool);
    command.args(way.read).args(["-ss", &(from as f64 * PART).to_string(), "-t", &((to - from) as f64 * PART).to_string()]);
    command.arg("-i").arg(file(&source.path));
    // Each size is made from the next larger one, which is several times faster than from the film.
    let mut graph = String::from("[0:v:0]");
    for (at, rung) in rungs.iter().enumerate().rev() {
        let (_, width, ..) = LADDER.iter().find(|step| step.0 == rung.lines).ok_or_else(|| anyhow!("no such quality"))?;
        let format = way.format.map(|format| format!(",format={format}")).unwrap_or_default();
        graph += &format!("{}={width}:-2{format}", way.scale);
        graph += &if at == 0 { "[v0]".into() } else { format!(",split[v{at}][x{at}];[x{at}]") };
    }
    command.args(["-filter_complex", &graph]);
    let mut doors = vec![];
    for (at, rung) in rungs.iter().enumerate() {
        let (_, _, rate, most, sound) = LADDER.iter().find(|step| step.0 == rung.lines).expect("found above");
        let door = TcpListener::bind("127.0.0.1:0").await?;
        command.args(["-map", &format!("[v{at}]"), "-map", &format!("0:a:{}?", source.sound), "-map_metadata", "-1", "-map_chapters", "-1"]).args(way.write);
        command.args(["-b:v", &format!("{rate}k"), "-maxrate", &format!("{most}k"), "-bufsize", &format!("{most}k"), "-bf", "0", "-g", "9999"]);
        command.args(["-force_key_frames", &format!("expr:gte(t,n_forced*{PART})")]);
        // Every part carries its own picture settings, or the Windows player keeps those of the first quality.
        command.args(["-bsf:v", "dump_extra=freq=keyframe", "-c:a", "aac", "-ac", "2", "-ar", "48000", "-b:a", &format!("{sound}k")]);
        command.args(["-f", "mp4", "-movflags", "+empty_moov+delay_moov+default_base_moof+frag_keyframe+skip_trailer"]);
        command.arg(format!("tcp://127.0.0.1:{}", door.local_addr()?.port()));
        doors.push(door);
    }
    let mut child = command.spawn()?;
    let mut readers = tokio::task::JoinSet::new();
    for (rung, door) in doors.into_iter().enumerate() {
        let keep = keep.clone();
        readers.spawn(async move {
            let (stream, _) = door.accept().await?;
            cut(BufReader::with_capacity(1 << 18, stream), from, |index, bytes| keep(rung, index, bytes)).await
        });
    }
    let mut words = String::new();
    let mut errors = child.stderr.take().expect("piped above");
    // Its last words are read to the end, and the end is when it stops.
    let _ = errors.read_to_string(&mut words).await;
    let ended = child.wait().await?;
    if !ended.success() {
        bail!("the maker stopped: {}", words.trim().replace('\n', " / "));
    }
    while let Some(read) = readers.join_next().await {
        read??;
    }
    Ok(())
}

/// The text subtitles inside a film, as files. Those a disc keeps as pictures stay out.
pub async fn subtitles(tool: &Path, film: &Path, tracks: &[(usize, String, bool)], stem: &str, folder: &Path) -> Result<Vec<Beside>> {
    if tracks.is_empty() {
        return Ok(vec![]);
    }
    let mut command = quiet(tool);
    command.arg("-i").arg(file(film));
    let name = |(track, language, is_ass): &(usize, String, bool)| format!("{stem}.{track}.{language}.{}", if *is_ass { "ass" } else { "srt" });
    for track in tracks {
        command.args(["-map", &format!("0:s:{}", track.0)]).arg(file(&folder.join(name(track))));
    }
    let ended = command.output().await?;
    if !ended.status.success() {
        bail!("{}", String::from_utf8_lossy(&ended.stderr).lines().last().unwrap_or_default());
    }
    Ok(tracks.iter().filter_map(|track| Some(Beside { name: name(track), bytes: std::fs::read(folder.join(name(track))).ok()? })).collect())
}

/// A name with a colon in it would be taken for an address.
fn file(path: &Path) -> std::ffi::OsString {
    let mut name = std::ffi::OsString::from("file:");
    name.push(path);
    name
}

fn number(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(bytes.get(at..at + 4).ok_or_else(|| anyhow!("a part is broken"))?.try_into()?))
}

/// The boxes inside a box: name, where its content begins, and where it ends.
fn boxes(bytes: &[u8], mut at: usize, end: usize) -> Vec<(&[u8], usize, usize)> {
    let mut found = vec![];
    while at + 8 <= end {
        let size = number(bytes, at).unwrap_or(0) as usize;
        if size < 8 || at + size > end {
            break;
        }
        found.push((&bytes[at + 4..at + 8], at + 8, at + size));
        at += size;
    }
    found
}

fn find<'a>(bytes: &'a [u8], from: usize, to: usize, path: &[&[u8]]) -> Option<(usize, usize)> {
    let (_, from, to) = boxes(bytes, from, to).into_iter().find(|(name, ..)| *name == path[0])?;
    if path.len() == 1 { Some((from, to)) } else { find(bytes, from, to, &path[1..]) }
}

struct Track {
    id: u32,
    /// Units a second.
    scale: u32,
    is_picture: bool,
}

fn tracks(moov: &[u8]) -> Result<Vec<Track>> {
    let long = |at: usize| if moov.get(at) == Some(&1) { 8 } else { 0 };
    boxes(moov, 8, moov.len()).into_iter().filter(|(name, ..)| *name == b"trak").map(|(_, from, to)| {
        let place = |path: &[&[u8]]| find(moov, from, to, path).ok_or_else(|| anyhow!("a track without {:?}", String::from_utf8_lossy(path[path.len() - 1])));
        let (head, _) = place(&[b"tkhd"])?;
        let (clock, _) = place(&[b"mdia", b"mdhd"])?;
        let (kind, _) = place(&[b"mdia", b"hdlr"])?;
        Ok(Track { id: number(moov, head + 12 + long(head))?, scale: number(moov, clock + 12 + long(clock))?, is_picture: moov.get(kind + 8..kind + 12) == Some(b"vide") })
    }).collect()
}

/// Moves a fragment to its place in the film. Returns when its picture began before that, and how long it lasts, in seconds.
fn place(moof: &mut [u8], tracks: &[Track], shift: f64) -> Result<Option<(f64, f64)>> {
    let mut picture = None;
    let parts: Vec<_> = boxes(moof, 8, moof.len()).into_iter().filter(|(name, ..)| *name == b"traf").map(|(_, from, to)| (from, to)).collect();
    for (from, to) in parts {
        let need = |path: &[u8]| find(moof, from, to, &[path]).ok_or_else(|| anyhow!("a fragment is broken"));
        let ((head, _), (time, _)) = (need(b"tfhd")?, need(b"tfdt")?);
        let Some(track) = tracks.iter().find(|track| Some(track.id) == number(moof, head + 4).ok()) else { bail!("an unknown track") };
        let is_long = moof[time] == 1;
        let began = if is_long { (number(moof, time + 4)? as u64) << 32 | number(moof, time + 8)? as u64 } else { number(moof, time + 4)? as u64 };
        if track.is_picture {
            let has = number(moof, head)?;
            let each = if has & 8 != 0 { number(moof, head + 8 + if has & 1 != 0 { 8 } else { 0 } + if has & 2 != 0 { 4 } else { 0 })? as u64 } else { 0 };
            let mut lasts = 0;
            for (_, run, _) in boxes(moof, from, to).into_iter().filter(|(name, ..)| *name == b"trun") {
                let (has, count) = (number(moof, run)?, number(moof, run + 4)? as usize);
                if has & 0x100 == 0 {
                    lasts += count as u64 * each;
                    continue;
                }
                let first = run + 8 + 4 * [1, 4].iter().filter(|bit| has & **bit != 0).count();
                let row = 4 * [0x100, 0x200, 0x400, 0x800].iter().filter(|bit| has & **bit != 0).count();
                for sample in 0..count {
                    lasts += number(moof, first + sample * row)? as u64;
                }
            }
            picture = Some((began as f64 / track.scale as f64, lasts as f64 / track.scale as f64));
        }
        let now = began + (shift * track.scale as f64).round() as u64;
        if is_long {
            moof[time + 4..time + 12].copy_from_slice(&now.to_be_bytes());
        } else {
            moof[time + 4..time + 8].copy_from_slice(&u32::try_from(now)?.to_be_bytes());
        }
    }
    Ok(picture)
}

/// Cuts what ffmpeg writes into parts. Each one begins with its own opening, so it can stand alone.
async fn cut<F: std::future::Future<Output = ()>>(mut stream: BufReader<TcpStream>, first: u32, keep: impl Fn(u32, Vec<u8>) -> F) -> Result<()> {
    let (mut opening, mut known) = (vec![], vec![]);
    let mut moof = vec![];
    let mut part: Option<(u32, Vec<u8>)> = None;
    loop {
        let mut head = [0; 8];
        if let Err(error) = stream.read_exact(&mut head).await {
            if error.kind() == std::io::ErrorKind::UnexpectedEof { break } else { return Err(error.into()) }
        }
        let size = number(&head, 0)? as u64;
        if !(8..LARGEST).contains(&size) {
            bail!("a part is broken");
        }
        let mut bytes = head.to_vec();
        bytes.resize(size as usize, 0);
        stream.read_exact(&mut bytes[8..]).await?;
        match &head[4..] {
            b"ftyp" => opening = bytes,
            b"moov" => {
                known = tracks(&bytes)?;
                // Apple's player only takes this name. The settings in every part do no harm to it.
                if let Some(at) = bytes.windows(4).position(|name| name == b"hev1") {
                    bytes[at..at + 4].copy_from_slice(b"hvc1");
                }
                opening.extend(bytes);
            }
            b"moof" => moof = bytes,
            b"mdat" => {
                let Some((began, lasts)) = place(&mut moof, &known, first as f64 * PART)? else { continue };
                let index = first + ((began + 0.5) / PART) as u32;
                if part.as_ref().is_some_and(|(at, _)| *at != index) {
                    let (at, whole) = part.take().expect("looked at just now");
                    keep(at, whole).await;
                }
                let (_, whole) = part.get_or_insert_with(|| (index, [&(opening.len() as u32).to_le_bytes(), &opening[..]].concat()));
                whole.append(&mut moof);
                whole.append(&mut bytes);
                if began + lasts >= (index - first + 1) as f64 * PART - 0.1 {
                    let (at, whole) = part.take().expect("made just now");
                    keep(at, whole).await;
                }
            }
            _ => {}
        }
    }
    if let Some((at, whole)) = part {
        keep(at, whole).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_saves_something_is_made() {
        let lines = |width, kilobits| ladder(width, kilobits).iter().map(|rung| rung.lines).collect::<Vec<_>>();
        assert_eq!(lines(3840, 60_000.0), [240, 360, 480, 720, 1080]);
        assert_eq!(lines(1920, 3_000.0), [240, 360, 480]);
        assert_eq!(lines(640, 9_000.0), [240, 360]);
        assert!(lines(1920, 200.0).is_empty());
    }
}
