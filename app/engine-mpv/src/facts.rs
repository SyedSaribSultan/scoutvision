//! What a file says about itself, read without playing it, in the words of the contract.
//!
//! Track ids are the places of the streams in the file, as in the Apple engine. A choice remembered on a Mac
//! therefore fits here. mpv counts each kind of track on its own, so `Facts` keeps its numbers beside them.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use scoutvision_core::{AudioTrack, Chapter, DynamicRange, Objects, Picture, Probe, SubtitleKind, SubtitleTrack};

use crate::mpv::{error_text, Event, Mpv, Node};

/// The longest that opening a file may take.
const PATIENCE: Duration = Duration::from_secs(30);
/// Tracks that are decoded for a moment, to learn whether they carry heights.
const MOST_TRIED: usize = 8;

/// For every player that shows and plays nothing.
pub const QUIET: &[(&str, &str)] = &[
    ("config", "no"), ("terminal", "no"), ("load-scripts", "no"), ("ytdl", "no"), ("vo", "null"), ("ao", "null"), ("pause", "yes"),
    ("keep-open", "yes"), ("sub-auto", "no"), ("audio-file-auto", "no"), ("cover-art-auto", "no"), ("autoload-files", "no"), ("sid", "no"), ("hwdec", "no"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub probe: Probe,
    /// mpv's number and the contract's id of every track.
    audio: Vec<(i64, i64)>,
    subtitles: Vec<(i64, i64)>,
}

impl Facts {
    pub fn audio_number(&self, id: i64) -> Option<i64> { number(&self.audio, id) }
    pub fn subtitle_number(&self, id: i64) -> Option<i64> { number(&self.subtitles, id) }
    pub fn audio_id(&self, number: i64) -> Option<i64> { id(&self.audio, number) }
    pub fn subtitle_id(&self, number: i64) -> Option<i64> { id(&self.subtitles, number) }
}

fn number(pairs: &[(i64, i64)], id: i64) -> Option<i64> {
    pairs.iter().find(|pair| pair.1 == id).map(|pair| pair.0)
}
fn id(pairs: &[(i64, i64)], number: i64) -> Option<i64> {
    pairs.iter().find(|pair| pair.0 == number).map(|pair| pair.1)
}

/// The last file read. The shell probes a film right before it opens it, so opening reads nothing twice.
static LAST: Mutex<Option<(String, Arc<Facts>)>> = Mutex::new(None);

pub fn known(path: &str) -> Option<Arc<Facts>> {
    LAST.lock().unwrap().as_ref().filter(|(last, _)| last == path).map(|(_, facts)| facts.clone())
}

/// A file, or the address inside this computer of a film that is still arriving.
pub fn is_there(path: &str) -> bool {
    path.starts_with("http://127.0.0.1:") || Path::new(path).is_file()
}

/// Opens a film in a player of its own and waits for its first picture, or for its sound when it has none.
pub fn open(path: &str, more: &[(&str, &str)]) -> Result<Mpv, String> {
    if !is_there(path) {
        return Err("The file is no longer there.".into());
    }
    let options: Vec<_> = QUIET.iter().chain(more).copied().collect();
    let mpv = Mpv::new(&options)?;
    mpv.ask(&["loadfile".into(), path.into()])?;
    wait(&mpv, PATIENCE)?;
    Ok(mpv)
}

/// Waits for the next frame after opening or a jump.
pub fn wait(mpv: &Mpv, patience: Duration) -> Result<(), String> {
    let end = Instant::now() + patience;
    loop {
        match mpv.next(end.saturating_duration_since(Instant::now()).as_secs_f64()) {
            Some(Event::Restart) => return Ok(()),
            Some(Event::EndFile { error }) if error < 0 => return Err(format!("The file could not be opened: {}.", error_text(error))),
            Some(Event::EndFile { .. } | Event::Shutdown) | None => return Err("The file could not be read in time.".into()),
            Some(_) => {}
        }
    }
}

/// Blocks. Costs a few hundred milliseconds.
pub fn read(path: &str) -> Result<Arc<Facts>, String> {
    // FFmpeg's reader, because it alone gives language codes as they stand in the file.
    let mpv = open(path, &[("demuxer", "+lavf")])?;
    let list = mpv.get("track-list");
    let tracks = |kind: &'static str| {
        list.list().iter().filter(move |track| track.get("type").text() == Some(kind) && !track.get("external").flag())
    };
    let numbers = |kind| tracks(kind).filter_map(|t| Some((t.get("id").int()?, t.get("ff-index").int()?))).collect::<Vec<_>>();
    let (audio, subtitles) = (numbers("audio"), numbers("sub"));

    let mut sound: Vec<_> = tracks("audio").map(audio_track).collect();
    let mut tried = 0;
    for (&(number, _), track) in audio.iter().zip(&mut sound) {
        if !matches!(track.codec.as_str(), "truehd" | "eac3" | "dts") || tried == MOST_TRIED {
            continue;
        }
        tried += 1;
        let profile = track.profile.take().or_else(|| decoded_profile(path, number));
        track.objects = track.objects.or(objects(profile.as_deref()));
        track.profile = profile;
    }

    let video = tracks("video").find(|track| !track.get("albumart").flag() && !track.get("image").flag());
    let facts = Arc::new(Facts {
        probe: Probe {
            duration: mpv.get("duration").number().unwrap_or(0.0),
            audio: sound,
            subtitles: tracks("sub").map(subtitle_track).collect(),
            chapters: chapters(&mpv.get("chapter-list")),
            picture: video.map(|track| picture(track, &mpv.get("video-params"))),
        },
        audio,
        subtitles,
    });
    *LAST.lock().unwrap() = Some((path.into(), facts.clone()));
    Ok(facts)
}

/// mpv knows the profile of the one track it decodes. So each is played for a moment, without the picture.
fn decoded_profile(path: &str, number: i64) -> Option<String> {
    let mpv = open(path, &[("demuxer", "+lavf"), ("vid", "no"), ("aid", &number.to_string())]).ok()?;
    let list = mpv.get("track-list");
    let track = list.list().iter().find(|track| track.get("type").text() == Some("audio") && track.get("id").int() == Some(number))?;
    some(track.get("codec-profile"))
}

fn objects(profile: Option<&str>) -> Option<Objects> {
    let profile = profile?;
    if profile.contains("Atmos") {
        Some(Objects::Atmos)
    } else if profile.contains("DTS:X") {
        Some(Objects::Dtsx)
    } else {
        None
    }
}

fn some(node: &Node) -> Option<String> {
    node.text().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

pub fn audio_track(track: &Node) -> AudioTrack {
    let title = some(track.get("title"));
    let profile = some(track.get("codec-profile"));
    AudioTrack {
        id: track.get("ff-index").int().unwrap_or(-1),
        language: some(track.get("lang")),
        codec: codec(track),
        channels: track.get("demux-channel-count").int().unwrap_or(0) as u32,
        objects: objects(profile.as_deref()),
        is_default: track.get("default").flag(),
        is_commentary: title.as_ref().is_some_and(|title| title.to_lowercase().contains("commentary")),
        is_description: track.get("visual-impaired").flag(),
        title,
        profile,
    }
}

pub fn subtitle_track(track: &Node) -> SubtitleTrack {
    let codec = codec(track);
    let codec = match codec.as_str() {
        "hdmv_pgs_subtitle" => "pgs",
        "dvd_subtitle" => "vobsub",
        "dvb_subtitle" => "dvb",
        "srt" => "subrip",
        "ssa" => "ass",
        other => other,
    };
    SubtitleTrack {
        id: track.get("ff-index").int().unwrap_or(-1),
        title: some(track.get("title")),
        language: some(track.get("lang")),
        codec: codec.into(),
        kind: if ["pgs", "vobsub", "dvb", "xsub"].contains(&codec) { SubtitleKind::Picture } else { SubtitleKind::Text },
        is_default: track.get("default").flag(),
        is_forced: track.get("forced").flag(),
        is_hearing_impaired: track.get("hearing-impaired").flag(),
        is_external: track.get("external").flag(),
    }
}

fn codec(track: &Node) -> String {
    match track.get("codec").text().unwrap_or("") {
        "dca" => "dts".into(),
        codec => codec.into(),
    }
}

pub fn chapters(list: &Node) -> Vec<Chapter> {
    let mut chapters: Vec<_> = list
        .list()
        .iter()
        .map(|chapter| Chapter { title: some(chapter.get("title")).unwrap_or_default(), start: chapter.get("time").number().unwrap_or(0.0).max(0.0) })
        .collect();
    chapters.sort_by(|a, b| a.start.total_cmp(&b.start));
    for (index, chapter) in chapters.iter_mut().enumerate().filter(|(_, chapter)| chapter.title.is_empty()) {
        chapter.title = format!("Chapter {}", index + 1);
    }
    chapters
}

fn picture(track: &Node, params: &Node) -> Picture {
    let gamma = params.get("gamma").text().unwrap_or("");
    let profile = track.get("dolby-vision-profile").int();
    let source = match gamma {
        _ if profile.is_some() => DynamicRange::DolbyVision,
        // Only HDR10+ says how bright each scene is.
        "pq" if params.get("scene-max-r").number().is_some() => DynamicRange::Hdr10Plus,
        "pq" => DynamicRange::Hdr10,
        "hlg" => DynamicRange::Hlg,
        _ => DynamicRange::Sdr,
    };
    let width = track.get("demux-w").number().unwrap_or(0.0) * track.get("demux-par").number().filter(|par| *par > 0.0).unwrap_or(1.0);
    Picture {
        width: width.round() as u32,
        height: track.get("demux-h").int().unwrap_or(0) as u32,
        frame_rate: track.get("demux-fps").number().unwrap_or(0.0),
        bit_depth: params.get("pixelformat").text().map_or(0, bit_depth),
        codec: codec(track),
        source,
        dolby_vision_profile: profile.map(|profile| dolby_vision_name(profile, gamma)),
        shown: source,
    }
}

/// Profiles 8 and 10 are named with the kind of picture underneath, such as 8.1. The others are not.
fn dolby_vision_name(profile: i64, gamma: &str) -> String {
    let base = match gamma {
        "pq" => 1,
        "hlg" => 4,
        _ => 2,
    };
    if profile == 8 || profile == 10 { format!("{profile}.{base}") } else { profile.to_string() }
}

/// From a name such as "yuv420p10", "p010" or "gbrp12". Names without a depth have 8 bits.
fn bit_depth(format: &str) -> u32 {
    if let Some(depth) = format.strip_prefix("p0").or(format.strip_prefix("p2")).or(format.strip_prefix("p4")) {
        return depth.parse().unwrap_or(8);
    }
    let format = format.trim_end_matches("le").trim_end_matches("be");
    let digits = format.rsplit_once('p').map_or("", |(_, digits)| digits);
    match digits.parse() {
        Ok(depth @ 9..=16) => depth,
        _ => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depths() {
        for (name, depth) in [("yuv420p", 8), ("yuv420p10", 10), ("yuv420p10le", 10), ("p010", 10), ("p016", 16), ("nv12", 8), ("gbrp12", 12), ("yuv444p", 8), ("gray", 8)] {
            assert_eq!(bit_depth(name), depth, "{name}");
        }
    }

    #[test]
    fn dolby_vision() {
        assert_eq!(dolby_vision_name(8, "pq"), "8.1");
        assert_eq!(dolby_vision_name(8, "hlg"), "8.4");
        assert_eq!(dolby_vision_name(7, "pq"), "7");
    }
}
