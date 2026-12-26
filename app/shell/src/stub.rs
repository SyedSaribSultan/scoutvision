//! A pretend engine with the same C functions as the real library (feature `stub-engine`).
//! It "plays" an hour of nothing: the clock runs, there are two audio tracks, two subtitle tracks and
//! chapters. A file with "slow" in its name takes two seconds to probe, one with "broken" fails.

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use scoutvision_core::*;

use crate::player::nothing;

const LENGTH: f64 = 3600.0;
const TICK: Duration = Duration::from_millis(250);

type OnEvent = extern "C" fn(*const c_char);

static ENGINE: Mutex<Option<(OnEvent, Snapshot)>> = Mutex::new(None);

extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

#[no_mangle]
extern "C" fn sv_attach(_window: *mut c_void, on_event: OnEvent) -> *mut c_char {
    *ENGINE.lock().unwrap() = Some((on_event, nothing()));
    std::thread::spawn(|| loop {
        std::thread::sleep(TICK);
        unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), tick) };
    });
    std::ptr::null_mut()
}

#[no_mangle]
extern "C" fn sv_probe(path: *const c_char) -> *mut c_char {
    let path = text(path);
    if path.contains("slow") {
        std::thread::sleep(Duration::from_secs(2));
    }
    if path.contains("broken") {
        return give(&serde_json::json!({ "error": "The file is damaged." }));
    }
    give(&Probe {
        duration: LENGTH,
        audio: vec![audio(1, "eng", "truehd", 8, Some(Objects::Atmos)), audio(2, "hin", "ac3", 6, None)],
        subtitles: vec![subtitle(3, "eng", "subrip", false), subtitle(4, "fra", "hdmv_pgs_subtitle", false)],
        chapters: (0..6).map(|i| Chapter { title: format!("Chapter {}", i + 1), start: f64::from(i) * 600.0 }).collect(),
        picture: Some(Picture {
            width: 3840,
            height: 2160,
            frame_rate: 24.0,
            bit_depth: 10,
            codec: "hevc".into(),
            source: DynamicRange::DolbyVision,
            dolby_vision_profile: Some("8.1".into()),
            shown: DynamicRange::DolbyVision,
        }),
    })
}

#[no_mangle]
extern "C" fn sv_still(_path: *const c_char, _seconds: f64, out_path: *const c_char) -> *mut c_char {
    let written = std::fs::write(text(out_path), include_bytes!("../stub-ui/still.jpg"));
    written.map_or_else(|error| CString::new(error.to_string()).unwrap().into_raw(), |()| std::ptr::null_mut())
}

#[no_mangle]
extern "C" fn sv_cover(path: *const c_char, duration: f64, out_path: *const c_char) -> *mut c_char {
    sv_still(path, duration, out_path)
}

#[no_mangle]
extern "C" fn sv_preview(path: *const c_char, seconds: f64, out_path: *const c_char) -> *mut c_char {
    sv_still(path, seconds, out_path)
}

#[no_mangle]
extern "C" fn sv_open(json: *const c_char) {
    let open: EngineOpen = read(json);
    let Probe { duration, audio, mut subtitles, chapters, picture } = {
        let path = CString::new("film").unwrap();
        let probe = sv_probe(path.as_ptr());
        let read = read(probe);
        sv_free(probe);
        read
    };
    subtitles.extend(open.external_subtitles.iter().map(|file| external(file.id, &file.path, file.language.clone())));
    change(|now| {
        *now = Snapshot {
            state: PlayState::Loading,
            position: open.start_position,
            duration,
            audio,
            subtitles,
            audio_id: open.audio_id,
            subtitle_id: open.subtitle_id,
            chapters,
            picture,
            sound: Some(Sound { delivery: Delivery::Lossless, detail: "pretend sound".into() }),
            volume: open.volume,
            muted: open.muted,
            ..nothing()
        };
        vec![PlayerEvent::State { state: now.state }]
    });
}

#[no_mangle]
extern "C" fn sv_command(json: *const c_char) {
    let command: Command = read(json);
    change(|now| {
        let state = |now: &mut Snapshot, state| {
            now.state = state;
            vec![PlayerEvent::State { state }]
        };
        match command {
            Command::Play => state(now, PlayState::Playing),
            Command::Pause => state(now, PlayState::Paused),
            Command::Toggle if now.state == PlayState::Playing => state(now, PlayState::Paused),
            Command::Toggle => state(now, PlayState::Playing),
            Command::Stop => {
                *now = nothing();
                state(now, PlayState::Idle)
            }
            Command::Seek { position, .. } => {
                now.position = position.clamp(0.0, now.duration);
                vec![PlayerEvent::Position { position: now.position, buffered: now.position }]
            }
            Command::Speed { speed } => {
                now.speed = speed;
                vec![PlayerEvent::Speed { speed }]
            }
            Command::Volume { volume } => {
                now.volume = volume;
                vec![PlayerEvent::Volume { volume, muted: now.muted }]
            }
            Command::Mute { muted } => {
                now.muted = muted;
                vec![PlayerEvent::Volume { volume: now.volume, muted }]
            }
            Command::AudioTrack { id } => {
                now.audio_id = Some(id);
                vec![tracks(now)]
            }
            Command::SubtitleTrack { slot, id, .. } => {
                match slot {
                    SubtitleSlot::Main => now.subtitle_id = id,
                    SubtitleSlot::Second => now.second_subtitle_id = id,
                }
                vec![tracks(now), cues(slot, id)]
            }
            Command::AddSubtitle { path, language } => {
                let id = 20_000 + now.subtitles.len() as i64;
                now.subtitles.push(external(id, &path, language));
                now.subtitle_id = Some(id);
                vec![tracks(now), cues(SubtitleSlot::Main, Some(id))]
            }
            Command::AudioDelay { seconds } => {
                now.audio_delay = seconds;
                vec![PlayerEvent::Delays { audio: seconds, subtitles: now.subtitle_delay }]
            }
            Command::SubtitleDelay { seconds } => {
                now.subtitle_delay = seconds;
                vec![PlayerEvent::Delays { audio: now.audio_delay, subtitles: seconds }]
            }
            Command::MediaKeys { .. } | Command::ShapeSound { .. } | Command::Fade { .. } => vec![],
        }
    });
}

#[no_mangle]
extern "C" fn sv_snapshot() -> *mut c_char {
    ENGINE.lock().unwrap().as_ref().map_or(std::ptr::null_mut(), |(_, now)| give(now))
}

#[no_mangle]
extern "C" fn sv_free(text: *mut c_char) {
    drop(unsafe { CString::from_raw(text) });
}

extern "C" fn tick(_: *mut c_void) {
    change(|now| match now.state {
        PlayState::Loading => {
            now.state = PlayState::Playing;
            now.first_frame = true;
            vec![
                PlayerEvent::Duration { duration: now.duration },
                tracks(now),
                PlayerEvent::Chapters { chapters: now.chapters.clone() },
                PlayerEvent::Picture { picture: now.picture.clone().expect("set on opening") },
                PlayerEvent::Sound { sound: now.sound.clone().expect("set on opening") },
                cues(SubtitleSlot::Main, now.subtitle_id),
                PlayerEvent::FirstFrame,
                PlayerEvent::State { state: now.state },
            ]
        }
        PlayState::Playing => {
            now.position = (now.position + TICK.as_secs_f64() * now.speed).min(now.duration);
            now.buffered = (now.position + 60.0).min(now.duration);
            let mut events = vec![PlayerEvent::Position { position: now.position, buffered: now.buffered }];
            if now.position == now.duration {
                now.state = PlayState::Ended;
                events.push(PlayerEvent::State { state: now.state });
            }
            events
        }
        _ => vec![],
    });
}

/// Changes what is known, then sends the events. The lock is free again by then, as an event may lead to a call.
fn change(work: impl FnOnce(&mut Snapshot) -> Vec<PlayerEvent>) {
    let Some((on_event, events)) = ENGINE.lock().unwrap().as_mut().map(|(on_event, now)| (*on_event, work(now))) else {
        return;
    };
    for event in events {
        let json = CString::new(serde_json::to_string(&event).unwrap()).unwrap();
        on_event(json.as_ptr());
    }
}

fn tracks(now: &Snapshot) -> PlayerEvent {
    PlayerEvent::Tracks {
        audio: now.audio.clone(),
        subtitles: now.subtitles.clone(),
        audio_id: now.audio_id,
        subtitle_id: now.subtitle_id,
        second_subtitle_id: now.second_subtitle_id,
    }
}

/// A line every ten seconds, or none when the track is off.
fn cues(slot: SubtitleSlot, track: Option<i64>) -> PlayerEvent {
    let line = |i: i64| {
        let text = format!("Line {i} of track {}", track.unwrap_or_default());
        let runs = vec![TextRun { text, bold: false, italic: false, underline: false, color: None }];
        let start = i as f64 * 10.0;
        Cue { id: i, start, end: start + 4.0, body: CueBody::Text { runs, align: 2 } }
    };
    PlayerEvent::Cues { slot, cues: if track.is_some() { (0..360).map(line).collect() } else { vec![] } }
}

fn audio(id: i64, language: &str, codec: &str, channels: u32, objects: Option<Objects>) -> AudioTrack {
    AudioTrack {
        id,
        title: None,
        language: Some(language.into()),
        codec: codec.into(),
        profile: None,
        channels,
        objects,
        is_default: id == 1,
        is_commentary: false,
        is_description: false,
    }
}

fn subtitle(id: i64, language: &str, codec: &str, is_external: bool) -> SubtitleTrack {
    SubtitleTrack {
        id,
        title: None,
        language: Some(language.into()),
        codec: codec.into(),
        kind: if codec == "subrip" { SubtitleKind::Text } else { SubtitleKind::Picture },
        is_default: false,
        is_forced: false,
        is_hearing_impaired: false,
        is_external,
    }
}

fn external(id: i64, path: &str, language: Option<String>) -> SubtitleTrack {
    let title = Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned());
    SubtitleTrack { title, language, ..subtitle(id, "", "subrip", true) }
}

fn text(pointer: *const c_char) -> String {
    unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned()
}

fn read<T: serde::de::DeserializeOwned>(json: *const c_char) -> T {
    serde_json::from_str(&text(json)).expect("the shell sends what the contract says")
}

fn give(message: &impl serde::Serialize) -> *mut c_char {
    CString::new(serde_json::to_string(message).unwrap()).unwrap().into_raw()
}
