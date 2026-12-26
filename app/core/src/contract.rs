//! The player contract. The Rust mirror of `app/ui/src/contract.ts`: change both together.
//! Explained in `docs/CONTRACT.md`.
//!
//! A field that is null in TypeScript is an `Option` here. It is always written as null, and may be
//! left out when read, because the engine's encoder leaves empty fields out.

use serde::{Deserialize, Serialize};

macro_rules! message {
    ($($(#[$meta:meta])* $name:ident { $($(#[$field_meta:meta])* $field:ident: $type:ty),* $(,)? })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name { $($(#[$field_meta])* pub $field: $type),* }
    )*};
}

macro_rules! words {
    ($($(#[$meta:meta])* $name:ident { $($(#[$word_meta:meta])* $word:ident),* $(,)? })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name { $($(#[$word_meta])* $word),* }
    )*};
}

words! {
    PlayState { Idle, Loading, Playing, Paused, Seeking, Waiting, Ended, Error }
    /// Height sound carried by a track.
    Objects { Atmos, Dtsx }
    /// Text tracks take the interface's own style. Picture tracks keep the disc's look.
    SubtitleKind { Text, Picture }
    DynamicRange { Sdr, Hdr10, #[serde(rename = "hdr10plus")] Hdr10Plus, Hlg, DolbyVision }
    /// How the chosen track reaches the speakers.
    Delivery { Untouched, Lossless, Heights, Reencoded, Decoded, None }
    SubtitleSlot { Main, Second }
    /// The keys on the keyboard, on headphones and in the system's Now Playing panel.
    MediaKey { Previous, Next }
    ErrorKind { NotFound, CannotOpen, Unsupported, Interrupted, Other }
    SubtitleMode { Off, Forced, On }
    LibraryOrder { Name, Newest }
    /// Why the library cannot be shown. Denied is the system's own question answered with no.
    LibraryProblem { Denied, Other }
    /// Away: its drive is not connected, or the folder is gone. Denied: the system does not let the app read it.
    LibraryPlaceState { Here, Away, Denied }
    SubtitleSize { Tiny, Small, Medium, Large, Huge }
    SubtitleBorder { None, Black, Thick }
    SubtitleShadow { None, Subtle, Strong }
    SubtitleBackground { None, Soft, Solid }
    /// How the second language stands beside the first.
    SecondLook { SmallerAbove, SameAbove, SmallerBelow, SameBelow }
    /// How well a subtitle file from the web belongs to the open film. File: it was made for this very file.
    SubtitleFit { File, Release, Other }
    SubtitleSource { Subvault, OpenSubtitles }
    /// Why there are no subtitles from the web. Off is the viewer's own switch. Limit ends with the day.
    SubtitleTrouble { Off, NoKey, WrongKey, Limit, NoAnswer, Unusable }
    /// How far speech is lifted out of the rest.
    ClearVoices { Off, Some, More }
}

message! {
    AudioTrack {
        id: i64,
        /// The title written in the file, if any.
        title: Option<String>,
        /// ISO code as written in the file, such as "eng".
        language: Option<String>,
        /// Lower-case codec name, such as "truehd", "eac3", "dts".
        codec: String,
        /// Profile name when the codec has one, such as "DTS-HD MA".
        profile: Option<String>,
        channels: u32,
        objects: Option<Objects>,
        is_default: bool,
        is_commentary: bool,
        is_description: bool,
    }
    SubtitleTrack {
        id: i64,
        title: Option<String>,
        language: Option<String>,
        codec: String,
        kind: SubtitleKind,
        is_default: bool,
        is_forced: bool,
        is_hearing_impaired: bool,
        is_external: bool,
    }
    Chapter { title: String, start: f64 }
    Picture {
        width: u32,
        height: u32,
        /// Frames per second, 0 when unknown.
        frame_rate: f64,
        /// Bits per colour, such as 10. 0 when unknown.
        bit_depth: u32,
        codec: String,
        /// What the file is.
        source: DynamicRange,
        /// Dolby Vision profile, such as "7" or "8.1". None for anything else.
        dolby_vision_profile: Option<String>,
        /// What is being shown now.
        shown: DynamicRange,
    }
    Sound {
        delivery: Delivery,
        /// The engine's own words, for the details panel only.
        detail: String,
    }
    TextRun { text: String, bold: bool, italic: bool, underline: bool, color: Option<String> }
    Cue { id: i64, start: f64, end: f64, body: CueBody }
    PlayerError { kind: ErrorKind, message: String }
    Film {
        /// Recognises the film by its content, so a rename keeps its place.
        id: String,
        path: String,
        /// A readable name made from the file name.
        title: String,
        /// Such as "Season 1, episode 9" or "2021". None when unknown.
        subtitle: Option<String>,
    }
    RecentFilm {
        #[serde(flatten)]
        film: Film,
        position: f64,
        duration: f64,
        /// ISO 8601, in UTC.
        watched_at: String,
        /// Path of a small picture of the frame where the viewer stopped. None until there is one.
        still: Option<String>,
    }
    /// Another film of the same folder.
    Neighbour {
        #[serde(flatten)]
        film: Film,
        /// True when the two belong together, as episodes do. Only then does one play after the other by itself.
        is_series: bool,
    }
    /// The films before and after the one that is open.
    Neighbours {
        previous: Option<Neighbour>,
        next: Option<Neighbour>,
    }
    Settings {
        audio_languages: Vec<String>,
        subtitle_languages: Vec<String>,
        subtitles: SubtitleMode,
        /// Experimental: rebuilt height sound from TrueHD Atmos and DTS:X.
        heights: bool,
        play_next: bool,
        volume: f64,
        library_order: LibraryOrder,
        subtitle_look: SubtitleLook,
        clear_voices: ClearVoices,
        /// Loud parts quieter, quiet parts louder.
        night_sound: bool,
        /// What friends call the viewer. Empty until the first party.
        name: String,
        /// The words about torrents were read once.
        knows_torrents: bool,
        /// May look up film details online.
        online_details: bool,
        /// May look for subtitles online.
        online_subtitles: bool,
    }
    /// How text subtitles are drawn. Pictures from a disc only follow the size and the height.
    SubtitleLook {
        /// The name of a font the app brings, or of one on this computer.
        font: String,
        size: SubtitleSize,
        /// Such as "#d3d3d3".
        color: String,
        border: SubtitleBorder,
        shadow: SubtitleShadow,
        background: SubtitleBackground,
        /// How far above the lower edge of the picture, in percent of its height.
        height: f64,
        /// For films with black bars: the text goes into the lower one.
        in_black_bar: bool,
        line_spacing: f64,
        bold: bool,
        /// Colours written in the subtitle file win over `color`.
        file_colors: bool,
        second: SecondLook,
    }
    /// One time a film was watched.
    View {
        film: Film,
        /// Path of a small picture. None until there is one.
        still: Option<String>,
        started_at: String,
        /// Seconds really watched.
        seen: f64,
        finished: bool,
        /// 2 when it was finished once before.
        time: u32,
    }
    /// A folder of the library, with everything in it.
    LibraryFolder {
        path: String,
        /// A readable name made from the folder name.
        title: String,
        /// Such as "Season 1" or "2021". None when unknown, or when the title says it.
        detail: Option<String>,
        /// When the newest film in it was added, in seconds since 1970.
        added: u64,
        folders: Vec<LibraryFolder>,
        films: Vec<LibraryFilm>,
    }
    LibraryFilm {
        path: String,
        title: String,
        detail: Option<String>,
        added: u64,
        /// False while the file is still being downloaded.
        ready: bool,
        /// Path of a small picture from the film. None until there is one.
        cover: Option<String>,
        /// 0 until the file has been read once.
        duration: f64,
        /// Where it goes on. 0 for a film not started, or finished.
        position: f64,
        watched: bool,
    }
    /// A folder the viewer added to the library. Its films are in `Library.folder`, under the same path.
    LibraryPlace {
        path: String,
        title: String,
        /// "Red Drive", or "E:". None on the computer's own disk.
        drive: Option<String>,
        state: LibraryPlaceState,
    }
    /// The answer of the `library` command. Without a folder there is a problem.
    Library { folder: Option<LibraryFolder>, problem: Option<LibraryProblem>, places: Vec<LibraryPlace> }
    Snapshot {
        film: Option<Film>,
        state: PlayState,
        position: f64,
        buffered: f64,
        duration: f64,
        audio: Vec<AudioTrack>,
        subtitles: Vec<SubtitleTrack>,
        audio_id: Option<i64>,
        subtitle_id: Option<i64>,
        second_subtitle_id: Option<i64>,
        chapters: Vec<Chapter>,
        picture: Option<Picture>,
        sound: Option<Sound>,
        first_frame: bool,
        volume: f64,
        muted: bool,
        speed: f64,
        audio_delay: f64,
        subtitle_delay: f64,
        error: Option<PlayerError>,
    }
    /// What `sv_probe` returns.
    Probe {
        duration: f64,
        audio: Vec<AudioTrack>,
        subtitles: Vec<SubtitleTrack>,
        chapters: Vec<Chapter>,
        picture: Option<Picture>,
    }
    /// A subtitle file found beside the film.
    ExternalSubtitle {
        /// Given here: 10000, 10001 and so on. The engine reports the track under this id.
        id: i64,
        path: String,
        language: Option<String>,
        is_forced: bool,
        is_hearing_impaired: bool,
    }
    /// A subtitle file on the web that can be taken.
    FoundSubtitle {
        id: String,
        /// ISO code, such as "eng".
        language: String,
        /// The versions of the film it was made for, as its maker wrote them. May be empty.
        release: String,
        fit: SubtitleFit,
        is_hearing_impaired: bool,
    }
    /// The answer of `find_subtitles`, best match first. Empty without trouble means there are none.
    SubtitleSearch { found: Vec<FoundSubtitle>, source: Option<SubtitleSource>, trouble: Option<SubtitleTrouble> }
    /// What `sv_open` takes.
    EngineOpen {
        path: String,
        title: String,
        subtitle: Option<String>,
        start_position: f64,
        audio_id: Option<i64>,
        subtitle_id: Option<i64>,
        external_subtitles: Vec<ExternalSubtitle>,
        heights: bool,
        clear_voices: ClearVoices,
        night_sound: bool,
        volume: f64,
        muted: bool,
    }
}

impl ExternalSubtitle {
    /// The file name, without its folder.
    pub(crate) fn name(&self) -> String {
        let name = std::path::Path::new(&self.path).file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

/// The `patch` of `set_settings`: only the fields to change.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsPatch {
    pub audio_languages: Option<Vec<String>>,
    pub subtitle_languages: Option<Vec<String>>,
    pub subtitles: Option<SubtitleMode>,
    pub heights: Option<bool>,
    pub play_next: Option<bool>,
    pub volume: Option<f64>,
    pub library_order: Option<LibraryOrder>,
    pub subtitle_look: Option<SubtitleLook>,
    pub clear_voices: Option<ClearVoices>,
    pub night_sound: Option<bool>,
    pub name: Option<String>,
    pub knows_torrents: Option<bool>,
    pub online_details: Option<bool>,
    pub online_subtitles: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CueBody {
    Text {
        runs: Vec<TextRun>,
        /// Numpad position, 2 is bottom centre.
        align: u8,
    },
    /// The box is in fractions of the video picture, 0 to 1.
    Picture { src: String, x: f64, y: f64, width: f64, height: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlayerEvent {
    Opened { film: Film },
    State { state: PlayState },
    Position { position: f64, buffered: f64 },
    Duration { duration: f64 },
    Tracks {
        audio: Vec<AudioTrack>,
        subtitles: Vec<SubtitleTrack>,
        audio_id: Option<i64>,
        subtitle_id: Option<i64>,
        second_subtitle_id: Option<i64>,
    },
    Chapters { chapters: Vec<Chapter> },
    Picture { picture: Picture },
    Sound { sound: Sound },
    FirstFrame,
    /// Replaces every cue known for that slot.
    Cues { slot: SubtitleSlot, cues: Vec<Cue> },
    Volume { volume: f64, muted: bool },
    Speed { speed: f64 },
    Delays { audio: f64, subtitles: f64 },
    Error { error: PlayerError },
    MediaKey { key: MediaKey },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    Play,
    Pause,
    Toggle,
    Stop,
    Seek {
        position: f64,
        /// Exact lands on the frame; fast on the nearest keyframe.
        exact: bool,
    },
    Speed { speed: f64 },
    Volume { volume: f64 },
    Mute { muted: bool },
    AudioTrack { id: i64 },
    SubtitleTrack {
        slot: SubtitleSlot,
        id: Option<i64>,
        /// Only for a moment, so it is not remembered as the viewer's choice.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        brief: bool,
    },
    AddSubtitle {
        path: String,
        /// Known for a file from the web. The engine names the track after it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
    AudioDelay { seconds: f64 },
    SubtitleDelay { seconds: f64 },
    /// From the shell alone: which of the two keys have somewhere to go.
    MediaKeys { previous: bool, next: bool },
    /// From the shell alone, when the setting changes.
    ShapeSound { clear_voices: ClearVoices, night_sound: bool },
    /// Quieter for the sleep timer, 0 to 1. The volume itself stays as it is. A new film starts at 1.
    Fade { level: f64 },
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            audio_languages: vec!["eng".into()],
            subtitle_languages: vec!["eng".into()],
            subtitles: SubtitleMode::On,
            heights: false,
            play_next: true,
            volume: 1.0,
            library_order: LibraryOrder::Name,
            subtitle_look: SubtitleLook::default(),
            clear_voices: ClearVoices::Off,
            night_sound: false,
            knows_torrents: false,
            online_details: true,
            online_subtitles: true,
            name: String::new(),
        }
    }
}

/// The owner's own look: small, light gray, with a black border and a soft shadow.
impl Default for SubtitleLook {
    fn default() -> Self {
        Self {
            font: "Courier Sans".into(),
            size: SubtitleSize::Small,
            color: "#d3d3d3".into(),
            border: SubtitleBorder::Black,
            shadow: SubtitleShadow::Subtle,
            background: SubtitleBackground::None,
            height: 6.0,
            in_black_bar: false,
            line_spacing: 1.3,
            bold: false,
            file_colors: true,
            second: SecondLook::SmallerAbove,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::{json, Value};

    /// Reads the JSON the interface writes, writes it again, and expects no difference.
    fn round_trip<T: Serialize + DeserializeOwned>(samples: &[Value]) {
        for sample in samples {
            let read: T = serde_json::from_value(sample.clone())
                .unwrap_or_else(|e| panic!("{e} in {sample}"));
            assert_eq!(&serde_json::to_value(read).unwrap(), sample);
        }
    }

    fn audio() -> Value {
        json!({"id": 1, "title": null, "language": "eng", "codec": "truehd", "profile": null,
            "channels": 8, "objects": "atmos", "isDefault": true, "isCommentary": false,
            "isDescription": false})
    }

    fn subtitle() -> Value {
        json!({"id": 2, "title": "Forced", "language": null, "codec": "subrip", "kind": "text",
            "isDefault": false, "isForced": true, "isHearingImpaired": false, "isExternal": false})
    }

    fn picture() -> Value {
        json!({"width": 3840, "height": 2160, "frameRate": 23.976, "bitDepth": 10, "codec": "hevc",
            "source": "dolbyVision", "dolbyVisionProfile": "8.1", "shown": "hdr10plus"})
    }

    fn film() -> Value {
        json!({"id": "abc", "path": "/a.mkv", "title": "A", "subtitle": null})
    }

    #[test]
    fn events() {
        let runs = json!([{"text": "Hi", "bold": true, "italic": false, "underline": false,
            "color": "#ffffff"}]);
        round_trip::<PlayerEvent>(&[
            json!({"type": "opened", "film": film()}),
            json!({"type": "state", "state": "playing"}),
            json!({"type": "position", "position": 1.5, "buffered": 9.0}),
            json!({"type": "duration", "duration": 5400.0}),
            json!({"type": "tracks", "audio": [audio()], "subtitles": [subtitle()], "audioId": 1,
                "subtitleId": null, "secondSubtitleId": 2}),
            json!({"type": "chapters", "chapters": [{"title": "One", "start": 0.0}]}),
            json!({"type": "picture", "picture": picture()}),
            json!({"type": "sound", "sound": {"delivery": "lossless", "detail": "FLAC 7.1"}}),
            json!({"type": "firstFrame"}),
            json!({"type": "cues", "slot": "main", "cues": [
                {"id": 1, "start": 1.0, "end": 2.0, "body": {"type": "text", "runs": runs, "align": 2}},
                {"id": 2, "start": 3.0, "end": 4.0, "body": {"type": "picture", "src": "data:,",
                    "x": 0.1, "y": 0.8, "width": 0.5, "height": 0.1}}]}),
            json!({"type": "volume", "volume": 1.0, "muted": false}),
            json!({"type": "speed", "speed": 1.25}),
            json!({"type": "delays", "audio": 0.1, "subtitles": -0.5}),
            json!({"type": "error", "error": {"kind": "cannotOpen", "message": "No"}}),
            json!({"type": "mediaKey", "key": "next"}),
        ]);
    }

    #[test]
    fn commands() {
        round_trip::<Command>(&[
            json!({"type": "play"}),
            json!({"type": "pause"}),
            json!({"type": "toggle"}),
            json!({"type": "stop"}),
            json!({"type": "seek", "position": 12.5, "exact": true}),
            json!({"type": "speed", "speed": 2.0}),
            json!({"type": "volume", "volume": 0.5}),
            json!({"type": "mute", "muted": true}),
            json!({"type": "audioTrack", "id": 3}),
            json!({"type": "subtitleTrack", "slot": "second", "id": null}),
            json!({"type": "subtitleTrack", "slot": "main", "id": 4}),
            json!({"type": "addSubtitle", "path": "/a.srt"}),
            json!({"type": "addSubtitle", "path": "/a.srt", "language": "eng"}),
            json!({"type": "audioDelay", "seconds": 0.05}),
            json!({"type": "subtitleDelay", "seconds": -0.05}),
            json!({"type": "mediaKeys", "previous": false, "next": true}),
            json!({"type": "subtitleTrack", "slot": "main", "id": 4, "brief": true}),
            json!({"type": "shapeSound", "clearVoices": "more", "nightSound": true}),
            json!({"type": "fade", "level": 0.5}),
        ]);
    }

    #[test]
    fn every_word() {
        let words = |list: &[&str]| list.iter().map(|w| json!(w)).collect::<Vec<_>>();
        round_trip::<PlayState>(&words(&[
            "idle", "loading", "playing", "paused", "seeking", "waiting", "ended", "error",
        ]));
        round_trip::<Objects>(&words(&["atmos", "dtsx"]));
        round_trip::<SubtitleKind>(&words(&["text", "picture"]));
        round_trip::<DynamicRange>(&words(&["sdr", "hdr10", "hdr10plus", "hlg", "dolbyVision"]));
        round_trip::<Delivery>(&words(&[
            "untouched", "lossless", "heights", "reencoded", "decoded", "none",
        ]));
        round_trip::<SubtitleSlot>(&words(&["main", "second"]));
        round_trip::<MediaKey>(&words(&["previous", "next"]));
        round_trip::<ErrorKind>(&words(&[
            "notFound", "cannotOpen", "unsupported", "interrupted", "other",
        ]));
        round_trip::<SubtitleMode>(&words(&["off", "forced", "on"]));
        round_trip::<SubtitleTrouble>(&words(&["off", "noKey", "wrongKey", "limit", "noAnswer", "unusable"]));
    }

    #[test]
    fn whole_messages() {
        round_trip::<RecentFilm>(&[json!({"id": "abc", "path": "/a.mkv", "title": "A",
            "subtitle": "2021", "position": 1.0, "duration": 2.0,
            "watchedAt": "2026-12-22T10:00:00.000Z", "still": "/stills/abc.jpg"})]);
        round_trip::<Neighbours>(&[json!({"previous": null, "next": {"id": "abc", "path": "/a.mkv", "title": "A",
            "subtitle": null, "isSeries": true}})]);
        round_trip::<Settings>(&[json!({"audioLanguages": ["eng"], "subtitleLanguages": ["eng"],
            "subtitles": "forced", "heights": false, "playNext": true, "volume": 1.0,
            "libraryOrder": "newest", "clearVoices": "some", "nightSound": true, "name": "Ali", "knowsTorrents": true, "onlineDetails": false, "onlineSubtitles": true,
            "subtitleLook": {"font": "Inter", "size": "huge", "color": "#ffffff", "border": "thick", "shadow": "strong",
                "background": "soft", "height": 10.0, "inBlackBar": true, "lineSpacing": 1.5, "bold": true, "fileColors": false,
                "second": "sameBelow"}})]);
        round_trip::<SubtitleSearch>(&[
            json!({"found": [{"id": "sv1", "language": "eng", "release": "WEB-DL", "fit": "release", "isHearingImpaired": false}],
                "source": "openSubtitles", "trouble": null}),
            json!({"found": [], "source": null, "trouble": "noKey"}),
        ]);
        round_trip::<View>(&[json!({"film": film(), "still": null, "startedAt": "2026-12-22T10:00:00.000Z", "seen": 60.0,
            "finished": true, "time": 2})]);
        round_trip::<Library>(&[
            json!({"folder": {"path": "/Movies & TV", "title": "Movies & TV", "detail": null, "added": 5, "folders": [],
                "films": [{"path": "/Movies & TV/a.mkv", "title": "A", "detail": "2021", "added": 5, "ready": true,
                    "cover": null, "duration": 60.0, "position": 0.0, "watched": true}]}, "problem": null,
                "places": [{"path": "/Volumes/Red Drive/Films", "title": "Films", "drive": "Red Drive", "state": "away"}]}),
            json!({"folder": null, "problem": "denied", "places": []}),
        ]);
        assert_eq!(
            serde_json::to_value(Settings::default()).unwrap()["subtitles"],
            json!("on")
        );
        round_trip::<Probe>(&[json!({"duration": 1.0, "audio": [audio()], "subtitles": [subtitle()],
            "chapters": [], "picture": picture()})]);
        round_trip::<EngineOpen>(&[json!({"path": "/a.mkv", "title": "A", "subtitle": null, "startPosition": 0.0, "audioId": 1,
            "subtitleId": null, "externalSubtitles": [{"id": 10000, "path": "/a.srt",
                "language": null, "isForced": true, "isHearingImpaired": false}],
            "heights": false, "clearVoices": "off", "nightSound": false, "volume": 1.0, "muted": true})]);
        round_trip::<Snapshot>(&[json!({"film": film(), "state": "paused", "position": 1.0,
            "buffered": 2.0, "duration": 3.0, "audio": [audio()], "subtitles": [subtitle()],
            "audioId": 1, "subtitleId": null, "secondSubtitleId": null, "chapters": [],
            "picture": null, "sound": null, "firstFrame": true, "volume": 1.0, "muted": false,
            "speed": 1.0, "audioDelay": 0.0, "subtitleDelay": 0.0, "error": null})]);
    }

    /// Swift leaves empty fields out instead of writing null, and writes 2 for 2.0.
    #[test]
    fn what_the_engine_writes() {
        let event = r#"{"type":"tracks","audio":[],"subtitles":[],"audioId":1}"#;
        let event: PlayerEvent = serde_json::from_str(event).unwrap();
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            json!({"type": "tracks", "audio": [], "subtitles": [], "audioId": 1, "subtitleId": null,
                "secondSubtitleId": null})
        );
        let event: PlayerEvent = serde_json::from_str(r#"{"type":"duration","duration":2}"#).unwrap();
        assert_eq!(event, PlayerEvent::Duration { duration: 2.0 });
    }
}
