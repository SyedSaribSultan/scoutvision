//! The one player of the app: mpv, and what the shell knows about it.
//!
//! mpv draws into the window from threads of its own and may wait for the main thread while it does. So nothing
//! here ever waits for mpv: commands are sent, and what mpv reports is kept in `heard`.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use scoutvision_core::{
    AudioTrack, ClearVoices, Command, Cue, Delivery, DynamicRange, EngineOpen, ErrorKind, ExternalSubtitle, MediaKey, PlayState, PlayerError, PlayerEvent,
    Snapshot, Sound, SubtitleKind, SubtitleSlot, SubtitleTrack,
};

use crate::facts::{self, Facts};
use crate::mpv::{error_text, Event, Mpv, Node};
use crate::cues;

const FIRST_ADDED: i64 = 20_000;
const TICK: Duration = Duration::from_millis(250);
/// How long the word on the picture waits for the screen's side of it.
const PICTURE_PATIENCE: Duration = Duration::from_secs(1);
/// The first of the words sent by the media keys.
const KEY: &str = "scoutvision-key";

macro_rules! observed {
    ($($name:ident $text:literal)*) => {
        #[derive(Clone, Copy, PartialEq)]
        #[repr(usize)]
        enum P { $($name),* }
        const OBSERVED: &[&str] = &[$($text),*];
    };
}
observed! {
    Path "path"
    Time "time-pos"
    Duration "duration"
    Buffered "demuxer-cache-time"
    Pause "pause"
    Seeking "seeking"
    Waiting "paused-for-cache"
    Ended "eof-reached"
    Tracks "track-list"
    Audio "aid"
    Main "sid"
    Second "secondary-sid"
    Target "video-target-params"
    SoundIn "audio-params"
    SoundOut "audio-out-params"
    Output "current-ao"
    MainText "sub-text/ass-full"
    MainStyles "sub-ass-extradata"
    SecondText "secondary-sub-text/ass-full"
}

pub struct Player {
    mpv: Mpv,
    pub out: Vec<PlayerEvent>,
    /// Everything reported so far. An event goes out when a value here changes.
    now: Snapshot,
    film: Option<EngineOpen>,
    facts: Option<Arc<Facts>>,
    /// Subtitle files: those beside the film, then those added while watching.
    files: Vec<ExternalSubtitle>,
    /// The latest value of everything in `OBSERVED`, and which of them are news.
    heard: Vec<Node>,
    news: Vec<bool>,
    /// Goes up with every film, so that late words about the last one are recognised.
    turn: u64,
    /// mpv has begun with this film.
    is_started: bool,
    /// Commands given while the film loads.
    waiting: Vec<Command>,
    first_frame_at: Option<Instant>,
    next_position: Instant,
    cues: [Vec<Cue>; 2],
    keys: (bool, bool),
    /// What the sleep timer leaves of the volume.
    fade: f64,
}

impl Player {
    /// `more` are the options that depend on the system: where to draw, and with what.
    pub fn new(more: &[(&str, &str)]) -> Result<Self, String> {
        let options = [
            ("config", "no"), ("terminal", "no"), ("load-scripts", "no"), ("ytdl", "no"), ("osc", "no"), ("osd-level", "0"), ("osd-bar", "no"),
            ("input-default-bindings", "no"), ("input-builtin-bindings", "no"), ("input-vo-keyboard", "no"), ("input-cursor", "no"),
            // The film stays open at its end. A jump back then goes on by itself.
            ("idle", "yes"), ("keep-open", "yes"), ("keep-open-pause", "no"),
            // Only what the shell found and asks for.
            ("sub-auto", "no"), ("audio-file-auto", "no"), ("cover-art-auto", "no"), ("autoload-files", "no"), ("sid", "no"),
            // The interface draws text. Pictures are drawn by mpv: see `show_pictures`.
            ("sub-visibility", "no"), ("secondary-sub-visibility", "no"),
            ("hwdec", "auto-safe"), ("background", "color"), ("background-color", "#000000"),
            ("audio-client-name", "ScoutVision"), ("title", "ScoutVision"),
        ];
        let options: Vec<_> = options.iter().chain(more).copied().collect();
        let mpv = Mpv::new(&options)?;
        if std::env::var_os("SV_LOG").is_some() {
            mpv.log("v");
        }
        for (key, word) in [("PLAYPAUSE", "toggle"), ("PLAYONLY", "play"), ("PAUSEONLY", "pause"), ("STOP", "pause"), ("NEXT", "next"), ("PREV", "previous")] {
            mpv.send(Node::List(vec!["keybind".into(), key.into(), format!("script-message {KEY} {word}").into()]));
        }
        Ok(Self {
            mpv,
            out: vec![],
            now: nothing(),
            film: None,
            facts: None,
            files: vec![],
            heard: vec![Node::None; OBSERVED.len()],
            news: vec![false; OBSERVED.len()],
            turn: 0,
            is_started: false,
            waiting: vec![],
            first_frame_at: None,
            next_position: Instant::now(),
            cues: Default::default(),
            keys: (false, false),
            fade: 1.0,
        })
    }

    pub fn mpv(&self) -> &Mpv {
        &self.mpv
    }

    pub fn snapshot(&self) -> Snapshot {
        self.now.clone()
    }

    fn emit(&mut self, event: PlayerEvent) {
        self.out.push(event);
    }

    // Opening

    pub fn open(&mut self, request: EngineOpen) {
        self.forget();
        self.facts = facts::known(&request.path);
        self.files = request.external_subtitles.clone();
        self.now = Snapshot {
            state: self.now.state,
            position: request.start_position,
            volume: request.volume.clamp(0.0, 1.0),
            muted: request.muted,
            ..nothing()
        };
        self.fade = 1.0;
        self.set_state(PlayState::Loading);
        self.apply_volume();
        self.shape_sound(request.clear_voices, request.night_sound);
        self.mpv.set("speed", 1.0);
        self.mpv.set("audio-delay", 0.0);
        self.mpv.set("sub-delay", 0.0);
        self.mpv.set("secondary-sub-delay", 0.0);
        self.mpv.set("pause", false);
        self.emit(PlayerEvent::Volume { volume: self.now.volume, muted: self.now.muted });
        self.emit(PlayerEvent::Speed { speed: 1.0 });
        self.emit(PlayerEvent::Delays { audio: 0.0, subtitles: 0.0 });

        let number = |number: Option<i64>, otherwise: &str| number.map_or(otherwise.to_owned(), |number| number.to_string());
        let audio = request.audio_id.and_then(|id| self.facts.as_ref()?.audio_number(id));
        let subtitle = request.subtitle_id.and_then(|id| self.facts.as_ref()?.subtitle_number(id));
        let options = vec![
            ("start".to_owned(), Node::from(format!("{:.3}", request.start_position.max(0.0)))),
            ("aid".to_owned(), number(audio, "auto").into()),
            ("sid".to_owned(), number(subtitle, "no").into()),
            ("secondary-sid".to_owned(), "no".into()),
            ("force-media-title".to_owned(), film_title(&request).into()),
        ];
        self.mpv.send(Node::Map(vec![
            ("name".into(), "loadfile".into()),
            ("url".into(), request.path.as_str().into()),
            ("flags".into(), "replace".into()),
            ("index".into(), Node::Int(-1)),
            ("options".into(), Node::Map(options)),
        ]));
        self.film = Some(request);
    }

    /// Lets go of the last film.
    fn forget(&mut self) {
        self.mpv.unobserve(self.turn);
        self.turn += 1;
        self.is_started = false;
        self.waiting.clear();
        self.heard.fill(Node::None);
        self.news.fill(false);
        self.first_frame_at = None;
        self.cues = Default::default();
        self.keys = (false, false);
    }

    /// The film is there. Listening starts only now, and mpv answers it with everything as it is.
    fn loaded(&mut self) {
        let Some(film) = &self.film else { return };
        self.mpv.unobserve(self.turn);
        self.heard.fill(Node::None);
        for name in OBSERVED {
            self.mpv.observe(self.turn, name);
        }
        let wanted = film.subtitle_id;
        for file in self.files.clone() {
            self.add_file(&file, wanted == Some(file.id));
        }
    }

    fn add_file(&self, file: &ExternalSubtitle, select: bool) {
        let words = ["sub-add", &file.path, if select { "select" } else { "auto" }, &file_name(&file.path), file.language.as_deref().unwrap_or("")];
        self.mpv.send(Node::List(words.iter().map(|word| Node::from(*word)).collect()));
    }

    // Commands

    pub fn command(&mut self, command: Command) {
        let needs_film = !matches!(
            command,
            Command::Stop | Command::Volume { .. } | Command::Mute { .. } | Command::AudioDelay { .. } | Command::SubtitleDelay { .. } | Command::MediaKeys { .. } | Command::ShapeSound { .. } | Command::Fade { .. }
        );
        if needs_film && self.film.is_none() {
            return;
        }
        if needs_film && !self.now.first_frame {
            self.waiting.push(command);
            return;
        }
        match command {
            Command::Play => self.play(),
            Command::Pause => self.mpv.set("pause", true),
            Command::Toggle if self.now.state == PlayState::Ended || self.is(P::Pause) => self.play(),
            Command::Toggle => self.mpv.set("pause", true),
            Command::Stop => self.stop(),
            Command::Seek { position, exact } => self.seek(position, exact),
            Command::Speed { speed } if speed > 0.0 => {
                self.now.speed = speed.clamp(0.25, 4.0);
                self.mpv.set("speed", self.now.speed);
                self.emit(PlayerEvent::Speed { speed: self.now.speed });
            }
            Command::Speed { .. } => {}
            Command::Volume { volume } => {
                self.now.volume = volume.clamp(0.0, 1.0);
                self.volume_changed();
            }
            Command::Mute { muted } => {
                self.now.muted = muted;
                self.volume_changed();
            }
            Command::AudioTrack { id } => {
                if let Some(number) = self.facts.as_ref().and_then(|facts| facts.audio_number(id)).or(Some(id).filter(|_| self.facts.is_none())) {
                    self.mpv.set("aid", number);
                }
            }
            Command::SubtitleTrack { slot, id, .. } => self.select(slot, id),
            Command::AddSubtitle { path, language } => self.add_subtitle(path, language),
            Command::AudioDelay { seconds } => {
                self.now.audio_delay = seconds.clamp(-2.0, 2.0);
                self.mpv.set("audio-delay", self.now.audio_delay);
                self.delays_changed();
            }
            Command::SubtitleDelay { seconds } => {
                self.now.subtitle_delay = seconds;
                self.mpv.set("sub-delay", seconds);
                self.mpv.set("secondary-sub-delay", seconds);
                self.delays_changed();
                self.refresh_cues();
            }
            Command::MediaKeys { previous, next } => self.keys = (previous, next),
            Command::ShapeSound { clear_voices, night_sound } => self.shape_sound(clear_voices, night_sound),
            Command::Fade { level } => {
                self.fade = level.clamp(0.0, 1.0);
                self.apply_volume();
            }
        }
    }

    fn play(&mut self) {
        if self.now.state == PlayState::Ended {
            self.seek(0.0, true);
        }
        self.mpv.set("pause", false);
    }

    fn stop(&mut self) {
        self.forget();
        self.film = None;
        self.facts = None;
        self.files.clear();
        self.mpv.send(Node::List(vec!["stop".into()]));
        self.now = Snapshot { state: self.now.state, volume: self.now.volume, muted: self.now.muted, ..nothing() };
        self.set_state(PlayState::Idle);
    }

    fn seek(&mut self, position: f64, exact: bool) {
        let target = if self.now.duration > 0.0 { position.min(self.now.duration) } else { position }.max(0.0);
        let how = if exact { "absolute+exact" } else { "absolute+keyframes" };
        self.mpv.send(Node::List(vec!["seek".into(), target.into(), how.into()]));
    }

    fn select(&mut self, slot: SubtitleSlot, id: Option<i64>) {
        let name = if slot == SubtitleSlot::Main { "sid" } else { "secondary-sid" };
        match id {
            None => self.mpv.set(name, "no"),
            Some(id) => {
                if let Some(number) = self.subtitle_number(id) {
                    self.mpv.set(name, number);
                }
            }
        }
    }

    fn add_subtitle(&mut self, path: String, language: Option<String>) {
        // A file dropped twice is the same track.
        if let Some(known) = self.files.iter().find(|file| file.path == path) {
            return self.select(SubtitleSlot::Main, Some(known.id));
        }
        let id = self.files.iter().map(|file| file.id + 1).max().unwrap_or(0).max(FIRST_ADDED);
        let file = ExternalSubtitle { id, path, language, is_forced: false, is_hearing_impaired: false };
        self.add_file(&file, true);
        self.files.push(file);
    }

    fn volume_changed(&mut self) {
        self.apply_volume();
        self.emit(PlayerEvent::Volume { volume: self.now.volume, muted: self.now.muted });
    }

    /// mpv takes the third power of its volume. The contract's is the plain strength of the sound, as on a Mac.
    fn apply_volume(&self) {
        self.mpv.set("volume", 100.0 * (self.now.volume * self.fade).cbrt());
        self.mpv.set("mute", self.now.muted);
    }

    /// The same steps as on a Mac. Voices are in the centre channel, so sound without one stays as it is.
    fn shape_sound(&self, voices: ClearVoices, night: bool) {
        let mut filters = vec![];
        let lift = match voices {
            ClearVoices::Off => None,
            ClearVoices::Some => Some(5.0),
            ClearVoices::More => Some(9.0),
        };
        if let Some(lift) = lift {
            // Only the frequencies of speech, so that music in the same channel does not take over.
            filters.push(format!("equalizer=f=2000:t=o:w=3:g={lift}:c=FC"));
        }
        if night {
            filters.push("acompressor=threshold=0.0316:ratio=4:makeup=3.16:attack=5:release=250".into());
        }
        if !filters.is_empty() {
            filters.push("alimiter=limit=0.89:level=0".into());
        }
        self.mpv.set("af", if filters.is_empty() { String::new() } else { format!("lavfi=[{}]", filters.join(",")) });
    }

    fn delays_changed(&mut self) {
        self.emit(PlayerEvent::Delays { audio: self.now.audio_delay, subtitles: self.now.subtitle_delay });
    }

    // From mpv

    /// Takes in everything mpv has said since the last time. Afterwards `out` holds the events to send.
    pub fn listen(&mut self) {
        while let Some(event) = self.mpv.next(0.0) {
            match event {
                Event::StartFile => self.is_started = self.film.is_some(),
                Event::FileLoaded => self.loaded(),
                Event::Restart => self.landed(),
                Event::EndFile { error } if error < 0 && self.is_started => self.ended_badly(error),
                Event::EndFile { .. } => {}
                Event::Property { id, name, value } if id == self.turn => {
                    if let Some(at) = OBSERVED.iter().position(|observed| *observed == name) {
                        self.heard[at] = value;
                        self.news[at] = true;
                    }
                }
                Event::Property { .. } => {}
                Event::Message(words) if words.first().is_some_and(|word| word == KEY) => self.key(words.get(1).map_or("", String::as_str)),
                Event::Message(_) => {}
                Event::Log(line) => eprintln!("{line}"),
                Event::Shutdown => break,
            }
        }
        self.refresh();
    }

    #[cfg(target_os = "linux")]
    pub fn showing(&self) -> crate::desktop::Showing {
        crate::desktop::Showing {
            title: self.film.as_ref().map(|film| film_title(film)),
            state: Some(self.now.state),
            duration: self.now.duration,
            previous: self.keys.0,
            next: self.keys.1,
        }
    }

    pub fn key(&mut self, word: &str) {
        if self.film.is_none() {
            return;
        }
        match word {
            "toggle" => self.command(Command::Toggle),
            "play" => self.command(Command::Play),
            "pause" => self.command(Command::Pause),
            "previous" if self.keys.0 => self.emit(PlayerEvent::MediaKey { key: MediaKey::Previous }),
            "next" if self.keys.1 => self.emit(PlayerEvent::MediaKey { key: MediaKey::Next }),
            _ => {}
        }
    }

    fn heard(&self, what: P) -> &Node {
        &self.heard[what as usize]
    }
    fn is(&self, what: P) -> bool {
        self.heard(what).flag()
    }
    fn has_news(&self, of: &[P]) -> bool {
        of.iter().any(|what| self.news[*what as usize])
    }

    /// True once mpv speaks about the film that was asked for last.
    fn is_current(&self) -> bool {
        self.film.as_ref().is_some_and(|film| self.is_started && self.heard(P::Path).text() == Some(&film.path))
    }

    fn landed(&mut self) {
        // The time of the new place may arrive only after this.
        if self.film.is_some() && self.is_started && self.first_frame_at.is_none() {
            self.first_frame_at = Some(Instant::now());
        }
    }

    fn refresh(&mut self) {
        if !self.is_current() {
            return;
        }
        if let Some(duration) = self.heard(P::Duration).number().filter(|duration| *duration > 0.0 && *duration != self.now.duration) {
            self.now.duration = duration;
            self.emit(PlayerEvent::Duration { duration });
        }
        if self.now.chapters.is_empty() {
            if let Some(chapters) = self.facts.as_ref().map(|facts| facts.probe.chapters.clone()).filter(|chapters| !chapters.is_empty()) {
                self.now.chapters = chapters.clone();
                self.emit(PlayerEvent::Chapters { chapters });
            }
        }
        if self.has_news(&[P::Tracks, P::Audio, P::Main, P::Second]) {
            self.refresh_tracks();
        }
        if self.first_frame_at.is_some() && !self.now.first_frame && self.heard(P::Time).number().is_some() {
            self.now.first_frame = true;
            self.emit(PlayerEvent::FirstFrame);
        }
        if self.now.first_frame {
            self.refresh_clock();
            self.refresh_picture();
            if self.now.sound.is_none() || self.has_news(&[P::Audio, P::Tracks, P::SoundIn, P::SoundOut, P::Output]) {
                self.refresh_sound();
            }
        }
        if self.has_news(&[P::MainText, P::SecondText, P::MainStyles, P::Main, P::Second, P::Tracks]) {
            self.refresh_cues();
        }
        self.news.fill(false);
        if self.now.first_frame {
            for command in std::mem::take(&mut self.waiting) {
                self.command(command);
            }
        }
    }

    fn refresh_clock(&mut self) {
        let last = self.now.position;
        if let Some(position) = self.heard(P::Time).number() {
            self.now.position = if self.now.duration > 0.0 { position.clamp(0.0, self.now.duration) } else { position.max(0.0) };
        }
        self.now.buffered = self.heard(P::Buffered).number().unwrap_or(0.0).max(self.now.position);

        let state = if self.is(P::Seeking) {
            PlayState::Seeking
        } else if self.is(P::Ended) {
            PlayState::Ended
        } else if self.is(P::Pause) {
            PlayState::Paused
        } else if self.is(P::Waiting) {
            PlayState::Waiting
        } else {
            PlayState::Playing
        };
        let runs = |state| matches!(state, PlayState::Playing | PlayState::Seeking | PlayState::Waiting);
        if state != self.now.state {
            // The last word on the position before it stands still, or after it jumped.
            if runs(self.now.state) || self.now.state == PlayState::Loading {
                self.emit_position();
            }
            self.set_state(state);
        } else if state == PlayState::Playing && Instant::now() >= self.next_position {
            self.emit_position();
        } else if !runs(state) && (self.now.position - last).abs() > 0.001 {
            // The place after a jump can come after the word that the jump is over.
            self.emit_position();
        }
    }

    fn emit_position(&mut self) {
        let now = Instant::now();
        self.next_position = (self.next_position + TICK).max(now + TICK / 2);
        self.emit(PlayerEvent::Position { position: self.now.position, buffered: self.now.buffered });
    }

    fn set_state(&mut self, state: PlayState) {
        if state != self.now.state {
            self.now.state = state;
            self.emit(PlayerEvent::State { state });
        }
    }

    fn ended_badly(&mut self, error: i32) {
        let Some(film) = &self.film else { return };
        let kind = match error {
            _ if !facts::is_there(&film.path) => ErrorKind::NotFound,
            -18 | -16 | -15 => ErrorKind::Unsupported,
            _ if self.now.first_frame => ErrorKind::Interrupted,
            -17 | -13 => ErrorKind::CannotOpen,
            _ => ErrorKind::Other,
        };
        let error = PlayerError { kind, message: format!("mpv: {}", error_text(error)) };
        self.now.error = Some(error.clone());
        self.waiting.clear();
        self.is_started = false;
        self.emit(PlayerEvent::Error { error });
        self.set_state(PlayState::Error);
    }

    // Tracks

    fn external_id(&self, track: &Node) -> Option<i64> {
        let path = track.get("external-filename").text()?;
        self.files.iter().find(|file| file.path == path).map(|file| file.id)
    }

    fn listed(&self, kind: &'static str) -> impl Iterator<Item = &Node> {
        self.heard(P::Tracks).list().iter().filter(move |track| track.get("type").text() == Some(kind))
    }

    /// mpv's number of a subtitle track. `None` for one that is not there, such as a file that was deleted.
    fn subtitle_number(&self, id: i64) -> Option<i64> {
        self.listed("sub").find(|track| self.subtitle_id(track) == Some(id)).and_then(|track| track.get("id").int())
    }

    fn subtitle_id(&self, track: &Node) -> Option<i64> {
        if track.get("external").flag() {
            return self.external_id(track);
        }
        let number = track.get("id").int()?;
        self.facts.as_ref().and_then(|facts| facts.subtitle_id(number)).or(track.get("ff-index").int())
    }

    fn audio_id(&self, track: &Node) -> Option<i64> {
        let number = track.get("id").int()?;
        self.facts.as_ref().and_then(|facts| facts.audio_id(number)).or(track.get("ff-index").int())
    }

    fn refresh_tracks(&mut self) {
        let probe = self.facts.as_ref().map(|facts| &facts.probe);
        let audio: Vec<AudioTrack> = self
            .listed("audio")
            .filter_map(|track| {
                let id = self.audio_id(track)?;
                // The probe knows more than the playing engine says of tracks it does not play.
                let probed = probe.and_then(|probe| probe.audio.iter().find(|track| track.id == id)).cloned();
                Some(probed.unwrap_or_else(|| AudioTrack { id, ..facts::audio_track(track) }))
            })
            .collect();
        let mut subtitles: Vec<SubtitleTrack> = self
            .listed("sub")
            .filter_map(|track| {
                let id = self.subtitle_id(track)?;
                if let Some(file) = self.files.iter().find(|file| file.id == id) {
                    return Some(SubtitleTrack {
                        id,
                        title: Some(file_name(&file.path)),
                        language: file.language.clone(),
                        is_default: false,
                        is_forced: file.is_forced,
                        is_hearing_impaired: file.is_hearing_impaired,
                        is_external: true,
                        ..facts::subtitle_track(track)
                    });
                }
                let probed = probe.and_then(|probe| probe.subtitles.iter().find(|track| track.id == id)).cloned();
                Some(probed.unwrap_or_else(|| SubtitleTrack { id, ..facts::subtitle_track(track) }))
            })
            .collect();
        subtitles.sort_by_key(|track| track.id);
        if audio.is_empty() && subtitles.is_empty() {
            return;
        }
        let chosen = |kind: &'static str, what: P| {
            let number = self.heard(what).int()?;
            self.listed(kind).find(|track| track.get("id").int() == Some(number))
        };
        let audio_id = chosen("audio", P::Audio).and_then(|track| self.audio_id(track));
        let subtitle_id = chosen("sub", P::Main).and_then(|track| self.subtitle_id(track));
        let second_subtitle_id = chosen("sub", P::Second).and_then(|track| self.subtitle_id(track));
        let now = &self.now;
        if (&audio, &subtitles, audio_id, subtitle_id, second_subtitle_id) == (&now.audio, &now.subtitles, now.audio_id, now.subtitle_id, now.second_subtitle_id) {
            return;
        }
        self.now.audio = audio.clone();
        self.now.subtitles = subtitles.clone();
        self.now.audio_id = audio_id;
        self.now.subtitle_id = subtitle_id;
        self.now.second_subtitle_id = second_subtitle_id;
        self.show_pictures();
        self.emit(PlayerEvent::Tracks { audio, subtitles, audio_id, subtitle_id, second_subtitle_id });
    }

    fn is_picture(&self, id: Option<i64>) -> bool {
        self.now.subtitles.iter().any(|track| Some(track.id) == id && track.kind == SubtitleKind::Picture)
    }

    /// Subtitles that are pictures are drawn by mpv, straight into the film.
    fn show_pictures(&self) {
        self.mpv.set("sub-visibility", self.is_picture(self.now.subtitle_id));
        self.mpv.set("secondary-sub-visibility", self.is_picture(self.now.second_subtitle_id));
    }

    fn refresh_cues(&mut self) {
        let shift = self.now.subtitle_delay;
        let read = |id: Option<i64>, text: P, styles: &str| match id {
            Some(_) if !self.is_picture(id) => cues::read(self.heard(text).text().unwrap_or(""), styles, shift),
            _ => vec![],
        };
        let styles = self.heard(P::MainStyles).text().unwrap_or("");
        let lines = [read(self.now.subtitle_id, P::MainText, styles), read(self.now.second_subtitle_id, P::SecondText, "")];
        for (at, (cues, slot)) in lines.into_iter().zip([SubtitleSlot::Main, SubtitleSlot::Second]).enumerate() {
            if cues != self.cues[at] {
                self.cues[at].clone_from(&cues);
                self.emit(PlayerEvent::Cues { slot, cues });
            }
        }
    }

    // Picture and sound

    fn refresh_picture(&mut self) {
        let target = self.heard(P::Target).get("gamma").text();
        // Without the screen's side "shown" would be a guess, and change a moment later.
        if target.is_none() && self.first_frame_at.is_none_or(|at| at.elapsed() < PICTURE_PATIENCE) {
            return;
        }
        let shown = match target {
            Some("pq") => DynamicRange::Hdr10,
            Some("hlg") => DynamicRange::Hlg,
            _ => DynamicRange::Sdr,
        };
        let Some(mut picture) = self.facts.as_ref().and_then(|facts| facts.probe.picture.clone()) else { return };
        picture.shown = shown;
        if self.now.picture.as_ref() != Some(&picture) {
            self.now.picture = Some(picture.clone());
            self.emit(PlayerEvent::Picture { picture });
        }
    }

    fn refresh_sound(&mut self) {
        let sound = match self.now.audio.iter().find(|track| Some(track.id) == self.now.audio_id) {
            None if self.now.audio.is_empty() => Sound { delivery: Delivery::None, detail: "The file has no sound".into() },
            None => Sound { delivery: Delivery::None, detail: "No track plays".into() },
            Some(track) => {
                let (source, out) = (self.heard(P::SoundIn), self.heard(P::SoundOut));
                let Some(format) = out.get("format").text() else { return };
                let (channels, before) = (out.get("channel-count").int().unwrap_or(0), source.get("channel-count").int().unwrap_or(0));
                let layout = out.get("hr-channels").text().unwrap_or("");
                let output = self.heard(P::Output).text().unwrap_or("");
                let name = track.codec.to_uppercase();
                if format.starts_with("spdif") {
                    Sound { delivery: Delivery::Untouched, detail: format!("{name} over {output}") }
                } else {
                    let whole = is_lossless(track) && channels >= before;
                    let delivery = if whole { Delivery::Lossless } else { Delivery::Decoded };
                    Sound { delivery, detail: format!("{name} → PCM {layout} over {output}") }
                }
            }
        };
        if self.now.sound.as_ref() != Some(&sound) {
            self.now.sound = Some(sound.clone());
            self.emit(PlayerEvent::Sound { sound });
        }
    }
}

fn is_lossless(track: &AudioTrack) -> bool {
    ["truehd", "mlp", "flac", "alac"].contains(&track.codec.as_str())
        || track.codec.starts_with("pcm_")
        || track.codec == "dts" && track.profile.as_ref().is_some_and(|profile| profile.contains("MA"))
}

fn film_title(film: &EngineOpen) -> String {
    film.subtitle.as_ref().map_or(film.title.clone(), |subtitle| format!("{} · {subtitle}", film.title))
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or(path.into(), |name| name.to_string_lossy().into_owned())
}

fn nothing() -> Snapshot {
    Snapshot {
        film: None,
        state: PlayState::Idle,
        position: 0.0,
        buffered: 0.0,
        duration: 0.0,
        audio: vec![],
        subtitles: vec![],
        audio_id: None,
        subtitle_id: None,
        second_subtitle_id: None,
        chapters: vec![],
        picture: None,
        sound: None,
        first_frame: false,
        volume: 1.0,
        muted: false,
        speed: 1.0,
        audio_delay: 0.0,
        subtitle_delay: 0.0,
        error: None,
    }
}
