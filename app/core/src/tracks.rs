//! Which audio and subtitle track a film opens with.

use std::cmp::Reverse;
use std::path::Path;

use crate::language::canonical;
use crate::{
    AudioTrack, ExternalSubtitle, Objects, Probe, Saved, SavedSubtitle, Settings, SubtitleKind, SubtitleMode,
    SubtitleTrack,
};

/// The tracks a film opens with. None means no such track, or subtitles off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackChoice {
    pub audio_id: Option<i64>,
    pub subtitle_id: Option<i64>,
}

/// Picks the audio and subtitle track before the film opens. A saved choice wins while its track is still there.
/// `beside` comes from `subtitles_beside`. A track inside the film wins over a file that fits equally well.
pub fn choose_tracks(
    probe: &Probe,
    beside: &[ExternalSubtitle],
    settings: &Settings,
    saved: &Saved,
) -> TrackChoice {
    let subtitles: Vec<_> =
        probe.subtitles.iter().cloned().chain(beside.iter().map(as_track)).collect();
    let audio = saved
        .audio_id
        .and_then(|id| probe.audio.iter().find(|t| t.id == id))
        .or_else(|| best_audio(&probe.audio, &settings.audio_languages));

    let by_rule = || best_subtitle(&subtitles, audio, settings).map(|t| t.id);
    let subtitle_id = match &saved.subtitle {
        Some(SavedSubtitle::Off) => None,
        Some(SavedSubtitle::Track(id)) => {
            probe.subtitles.iter().map(|t| t.id).find(|there| there == id).or_else(by_rule)
        }
        Some(SavedSubtitle::File(name)) => {
            beside.iter().find(|file| file.name() == *name).map(|file| file.id).or_else(by_rule)
        }
        None => by_rule(),
    };
    TrackChoice { audio_id: audio.map(|t| t.id), subtitle_id }
}

fn best_audio<'a>(tracks: &'a [AudioTrack], languages: &[String]) -> Option<&'a AudioTrack> {
    let film_sound: Vec<_> = tracks.iter().filter(|t| !is_extra(t)).collect();
    let tracks = if film_sound.is_empty() { tracks.iter().collect() } else { film_sound };

    let language = first_match(languages, |wanted| {
        tracks.iter().any(|t| code(&t.language).as_ref() == Some(wanted))
    })
    .or_else(|| {
        let default = tracks.iter().find(|t| t.is_default).or(tracks.first())?;
        code(&default.language)
    });
    tracks
        .into_iter()
        .filter(|t| code(&t.language) == language)
        .min_by_key(|t| (quality(t), !t.is_default))
}

/// Commentary and audio description. Many files say so only in the title.
fn is_extra(track: &AudioTrack) -> bool {
    let title = track.title.as_deref().unwrap_or_default().to_lowercase();
    track.is_commentary
        || track.is_description
        || ["commentary", "audio description", "descriptive", "described"]
            .iter()
            .any(|word| title.contains(word))
}

/// Smaller is better: the kind of sound, then channels, then the codec.
fn quality(track: &AudioTrack) -> (u8, Reverse<u32>, u8) {
    let codec = track.codec.to_lowercase();
    let profile = track.profile.as_deref().unwrap_or_default().to_uppercase();
    let is_master = codec.starts_with("dts") && profile.contains("HD MA");
    let kind = match (codec.as_str(), track.objects) {
        ("truehd", Some(Objects::Atmos)) => 0,
        (_, Some(Objects::Dtsx)) => 1,
        _ if is_master => 2,
        ("truehd", _) => 3,
        ("eac3", Some(Objects::Atmos)) => 4,
        ("flac" | "alac" | "mlp", _) => 5,
        (c, _) if c.starts_with("pcm") => 5,
        _ => 6,
    };
    let codec_rank = match codec.as_str() {
        c if c.starts_with("dts") => u8::from(!profile.contains("HD")),
        "eac3" => 2,
        "ac3" => 3,
        "opus" => 4,
        "aac" => 5,
        "vorbis" => 6,
        "mp3" => 7,
        _ => 8,
    };
    (kind, Reverse(track.channels), codec_rank)
}

/// A subtitle file in the shape of a track, so that one rule judges both.
fn as_track(file: &ExternalSubtitle) -> SubtitleTrack {
    let extension = Path::new(&file.path).extension().unwrap_or_default();
    let codec = extension.to_string_lossy().to_lowercase();
    let is_picture = ["idx", "sup"].contains(&codec.as_str());
    SubtitleTrack {
        id: file.id,
        title: None,
        language: file.language.clone(),
        kind: if is_picture { SubtitleKind::Picture } else { SubtitleKind::Text },
        codec,
        is_default: false,
        is_forced: file.is_forced,
        is_hearing_impaired: file.is_hearing_impaired,
        is_external: true,
    }
}

fn best_subtitle<'a>(
    tracks: &'a [SubtitleTrack],
    audio: Option<&AudioTrack>,
    settings: &Settings,
) -> Option<&'a SubtitleTrack> {
    let languages = if settings.subtitle_languages.is_empty() {
        &settings.audio_languages
    } else {
        &settings.subtitle_languages
    };
    // Sound without a language tag counts as understood: it is far more often plain than foreign.
    let is_foreign = audio.and_then(|t| code(&t.language)).is_some_and(|spoken| {
        !settings
            .audio_languages
            .iter()
            .chain(&settings.subtitle_languages)
            .any(|l| canonical(l).as_ref() == Some(&spoken))
    });

    let forced = || {
        in_languages(tracks, languages, |t| is_forced(t))
            .into_iter()
            .min_by_key(|t| (t.is_external, !t.is_default, t.kind != SubtitleKind::Text))
    };
    let full = || {
        in_languages(tracks, languages, |t| !is_forced(t)).into_iter().min_by_key(|t| {
            (
                has_word(t.title.as_deref().unwrap_or_default(), &["commentary"]),
                is_hearing_impaired(t),
                t.is_external,
                // Text is drawn sharp at any size and is there at once after a jump. A picture is neither.
                t.kind != SubtitleKind::Text,
                !t.is_default,
            )
        })
    };
    match settings.subtitles {
        SubtitleMode::Off => None,
        SubtitleMode::Forced if !is_foreign => forced(),
        SubtitleMode::Forced | SubtitleMode::On => full().or_else(forced),
    }
}

/// The wanted tracks in the first language that has any. Without one, files that name no language:
/// a file put beside a film is nearly always in the viewer's own.
fn in_languages<'a>(
    tracks: &'a [SubtitleTrack],
    languages: &[String],
    wanted: impl Fn(&SubtitleTrack) -> bool,
) -> Vec<&'a SubtitleTrack> {
    let tracks: Vec<_> = tracks.iter().filter(|t| wanted(t)).collect();
    let language =
        first_match(languages, |l| tracks.iter().any(|t| code(&t.language).as_ref() == Some(l)));
    match language {
        Some(l) => tracks.into_iter().filter(|t| code(&t.language).as_ref() == Some(&l)).collect(),
        None if languages.is_empty() => Vec::new(),
        None => {
            tracks.into_iter().filter(|t| t.is_external && code(&t.language).is_none()).collect()
        }
    }
}

fn is_forced(track: &SubtitleTrack) -> bool {
    track.is_forced || track.title.as_deref().is_some_and(says_forced)
}

fn is_hearing_impaired(track: &SubtitleTrack) -> bool {
    track.is_hearing_impaired || track.title.as_deref().is_some_and(says_hearing_impaired)
}

/// "FRC" and "Signs" are how some releases mark forced subtitles, in a title or a file name.
pub fn says_forced(text: &str) -> bool {
    has_word(text, &["forced", "frc", "signs"])
}

pub fn says_hearing_impaired(text: &str) -> bool {
    has_word(text, &["sdh", "cc", "hearing"])
}

fn has_word(text: &str, words: &[&str]) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| words.contains(&word))
}

fn first_match(languages: &[String], found: impl Fn(&String) -> bool) -> Option<String> {
    languages.iter().filter_map(|l| canonical(l)).find(found)
}

fn code(language: &Option<String>) -> Option<String> {
    canonical(language.as_deref()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        names: Vec<String>,
        probe: Probe,
    }

    /// Track data of real files, read with mediainfo. Files with equal tracks share one entry.
    fn films() -> Vec<Fixture> {
        serde_json::from_str(include_str!("../fixtures/films.json")).unwrap()
    }

    fn probe(name: &str) -> Probe {
        let films = films();
        let found = films.into_iter().find(|f| f.names.iter().any(|n| n.starts_with(name)));
        found.unwrap_or_else(|| panic!("no fixture for {name}")).probe
    }

    fn pick(probe: &Probe, settings: &Settings) -> (Option<i64>, Option<i64>) {
        let choice = choose_tracks(probe, &[], settings, &Saved::default());
        (choice.audio_id, choice.subtitle_id)
    }

    fn settings(audio: &[&str], subtitles: &[&str], mode: SubtitleMode) -> Settings {
        Settings {
            audio_languages: audio.iter().map(|l| l.to_string()).collect(),
            subtitle_languages: subtitles.iter().map(|l| l.to_string()).collect(),
            subtitles: mode,
            ..Settings::default()
        }
    }

    /// English, with subtitles only where something else is spoken.
    fn foreign_only() -> Settings {
        settings(&["eng"], &["eng"], SubtitleMode::Forced)
    }

    fn audio(id: i64, language: &str, codec: &str, channels: u32) -> AudioTrack {
        AudioTrack {
            id,
            title: None,
            language: (!language.is_empty()).then(|| language.into()),
            codec: codec.into(),
            profile: None,
            channels,
            objects: None,
            is_default: false,
            is_commentary: false,
            is_description: false,
        }
    }

    fn subtitle(id: i64, language: &str, title: &str) -> SubtitleTrack {
        SubtitleTrack {
            id,
            title: (!title.is_empty()).then(|| title.into()),
            language: (!language.is_empty()).then(|| language.into()),
            codec: "subrip".into(),
            kind: SubtitleKind::Text,
            is_default: false,
            is_forced: false,
            is_hearing_impaired: false,
            is_external: false,
        }
    }

    fn with(audio: Vec<AudioTrack>, subtitles: Vec<SubtitleTrack>) -> Probe {
        Probe { duration: 0.0, audio, subtitles, chapters: vec![], picture: None }
    }

    fn best(tracks: Vec<AudioTrack>) -> i64 {
        best_audio(&tracks, &["eng".into()]).unwrap().id
    }

    #[test]
    fn real_films_with_subtitles_on_forced_and_off() {
        // Film, audio, forced subtitles, subtitles when on.
        let table = [
            ("Doctor Marlow", 1, Some(3), Some(2)),
            ("Tide.Part.Two", 1, None, Some(4)),
            ("Ancients", 1, None, None),
            ("Kestrel - S01.E03", 1, None, Some(3)),
            ("Kestrel - S01.E04", 1, None, Some(3)),
            ("Kestrel - S01.E05", 1, None, Some(3)),
            ("Kestrel - S01.E06", 1, None, Some(3)),
            ("Just.Suppose.S01E01", 1, None, Some(2)),
            ("Just.Suppose.S01E09", 1, None, Some(2)),
            ("Night.Heron.S01E01", 1, None, Some(2)),
            ("Shen-Lo", 3, Some(5), Some(6)),
            ("Paper-Man - The Long Road", 1, None, Some(2)),
            ("Paper-Man Far from Shore", 1, None, Some(3)),
            ("Paper-Man.Reunion", 1, Some(14), Some(15)),
            ("MaraVision.S01E01", 1, None, Some(7)),
            ("MaraVision.S01E03", 1, None, Some(4)),
            ("MaraVision.S01E05", 0, None, Some(3)),
        ];
        for (name, audio, when_forced, when_on) in table {
            let probe = probe(name);
            assert_eq!(pick(&probe, &foreign_only()), (Some(audio), when_forced), "{name}");
            assert_eq!(pick(&probe, &Settings::default()), (Some(audio), when_on), "{name}, on");
            let off = settings(&["eng"], &["eng"], SubtitleMode::Off);
            assert_eq!(pick(&probe, &off), (Some(audio), None), "{name}, off");
        }
        for film in films() {
            assert!(
                film.names.iter().all(|n| table.iter().any(|row| probe(row.0) == probe(n))),
                "not in the table: {:?}",
                film.names
            );
        }
    }

    #[test]
    fn real_films_in_other_languages() {
        let hindi = settings(&["hin"], &[], SubtitleMode::Forced);
        assert_eq!(pick(&probe("Shen-Lo"), &hindi), (Some(2), None));
        let italian = settings(&["ita"], &["ita"], SubtitleMode::Forced);
        assert_eq!(pick(&probe("Tide"), &italian), (Some(3), Some(7)));
        let french = settings(&["fre"], &["fre"], SubtitleMode::Forced);
        assert_eq!(pick(&probe("Paper-Man.Reunion"), &french).0, Some(5));
        // Ancients has no Japanese sound, so the first track plays.
        let japanese = settings(&["jpn"], &["jpn"], SubtitleMode::Forced);
        assert_eq!(pick(&probe("Ancients"), &japanese), (Some(1), None));
        // English sound for a German viewer with no German sound: full German subtitles.
        let german = settings(&["ger"], &["ger"], SubtitleMode::Forced);
        assert_eq!(pick(&probe("Paper-Man - The Long Road"), &german).0, Some(1));
        let chosen = pick(&probe("Doctor Marlow"), &german).1;
        assert_eq!(chosen, Some(8), "the full German track, not the one titled Forced");
    }

    #[test]
    fn quality_order() {
        let atmos = AudioTrack { objects: Some(Objects::Atmos), ..audio(1, "eng", "truehd", 8) };
        let dtsx = AudioTrack { objects: Some(Objects::Dtsx), ..audio(2, "eng", "dts", 8) };
        let master = AudioTrack { profile: Some("DTS-HD MA".into()), ..audio(3, "eng", "dts", 6) };
        let truehd = audio(4, "eng", "truehd", 8);
        let plus_atmos = AudioTrack { objects: Some(Objects::Atmos), ..audio(5, "eng", "eac3", 6) };
        let flac = audio(6, "eng", "flac", 6);
        let pcm = audio(7, "eng", "pcm_s24le", 2);
        let aac = audio(8, "eng", "aac", 8);
        let dts = audio(9, "eng", "dts", 6);
        let plus = audio(10, "eng", "eac3", 6);
        let ac3 = audio(11, "eng", "ac3", 6);
        let stereo = audio(12, "eng", "ac3", 2);
        let mut tracks = vec![
            stereo, ac3, plus, dts, aac, pcm, flac, plus_atmos, truehd, master, dtsx, atmos,
        ];
        for expected in 1..=12 {
            assert_eq!(best(tracks.clone()), expected);
            tracks.pop();
        }
    }

    #[test]
    fn default_flag_only_breaks_a_tie() {
        let default = AudioTrack { is_default: true, ..audio(2, "eng", "ac3", 6) };
        assert_eq!(best(vec![audio(1, "eng", "ac3", 6), default.clone()]), 2);
        assert_eq!(best(vec![audio(1, "eng", "eac3", 6), default]), 1);
    }

    #[test]
    fn commentary_never_wins_unless_alone() {
        let flagged = AudioTrack { is_commentary: true, ..audio(1, "eng", "flac", 6) };
        let titled =
            AudioTrack { title: Some("Director's Commentary".into()), ..audio(2, "eng", "ac3", 6) };
        let described = AudioTrack { is_description: true, ..audio(3, "eng", "ac3", 6) };
        let film = audio(4, "jpn", "aac", 2);
        assert_eq!(best(vec![flagged.clone(), titled, described, film]), 4);
        assert_eq!(best(vec![flagged]), 1);
    }

    #[test]
    fn languages_go_in_order_and_untagged_ranks_below_a_match() {
        let tracks = vec![audio(1, "", "truehd", 8), audio(2, "ger", "ac3", 6), audio(3, "en", "aac", 2)];
        let by = |languages: &[&str]| {
            let languages: Vec<_> = languages.iter().map(|l| l.to_string()).collect();
            best_audio(&tracks, &languages).unwrap().id
        };
        assert_eq!(by(&["eng"]), 3);
        assert_eq!(by(&["deu", "eng"]), 2);
        assert_eq!(by(&["jpn", "eng"]), 3);
        assert_eq!(by(&["jpn"]), 1, "nothing matches and nothing is default: the first track's group");
    }

    #[test]
    fn without_a_match_the_default_language_plays_at_its_best() {
        let default = AudioTrack { is_default: true, ..audio(2, "jpn", "ac3", 2) };
        let tracks = vec![audio(1, "kor", "truehd", 8), default, audio(3, "jpn", "flac", 6)];
        assert_eq!(best(tracks), 3);
    }

    #[test]
    fn the_plain_dialogue_in_text_comes_first() {
        let sound = || vec![audio(1, "eng", "aac", 2)];
        let picture = |id| SubtitleTrack { kind: SubtitleKind::Picture, is_default: true, ..subtitle(id, "eng", "") };
        let tracks = vec![subtitle(2, "eng", "Forced"), subtitle(3, "eng", "SDH"), picture(4), subtitle(5, "eng", "")];
        for (count, chosen) in [(4, 5), (3, 4), (2, 3), (1, 2)] {
            let film = with(sound(), tracks[..count].to_vec());
            assert_eq!(pick(&film, &Settings::default()).1, Some(chosen), "of the first {count}");
        }
    }

    #[test]
    fn foreign_sound_brings_full_subtitles() {
        let subtitles = vec![
            subtitle(10, "eng", "Forced"),
            subtitle(11, "eng", "SDH"),
            subtitle(12, "en", ""),
            subtitle(13, "jpn", ""),
        ];
        let film = with(vec![audio(1, "jpn", "aac", 2)], subtitles.clone());
        assert_eq!(pick(&film, &foreign_only()), (Some(1), Some(12)));
        let film = with(vec![audio(1, "jpn", "aac", 2)], subtitles[..2].to_vec());
        assert_eq!(pick(&film, &foreign_only()), (Some(1), Some(11)), "only one for the hard of hearing");
        let film = with(vec![audio(1, "", "aac", 2)], subtitles);
        assert_eq!(pick(&film, &foreign_only()), (Some(1), Some(10)), "unknown is not foreign");
    }

    #[test]
    fn subtitles_fall_back_to_the_audio_languages() {
        let film = with(vec![audio(1, "spa", "aac", 2)], vec![subtitle(2, "spa", "Forced")]);
        assert_eq!(pick(&film, &settings(&["es"], &[], SubtitleMode::Forced)), (Some(1), Some(2)));
    }

    #[test]
    fn a_saved_choice_wins_while_its_track_exists() {
        let film = probe("Shen-Lo");
        let choose = |audio_id, subtitle| {
            let saved = Saved { audio_id, subtitle, ..Saved::default() };
            let choice = choose_tracks(&film, &[], &foreign_only(), &saved);
            (choice.audio_id, choice.subtitle_id)
        };
        assert_eq!(choose(Some(4), Some(SavedSubtitle::Track(7))), (Some(4), Some(7)));
        assert_eq!(choose(None, Some(SavedSubtitle::Off)), (Some(3), None));
        assert_eq!(choose(Some(99), Some(SavedSubtitle::Track(99))), (Some(3), Some(5)));
        // Hindi chosen by hand: the viewer's languages do not include it, so full subtitles come on.
        assert_eq!(choose(Some(1), None), (Some(1), Some(6)));
    }

    /// A file named like "film.eng.forced.srt".
    fn file(id: i64, language: &str, name: &str) -> ExternalSubtitle {
        ExternalSubtitle {
            id,
            path: format!("/{name}"),
            language: (!language.is_empty()).then(|| language.into()),
            is_forced: says_forced(name),
            is_hearing_impaired: says_hearing_impaired(name),
        }
    }

    #[test]
    fn subtitle_files_are_judged_beside_the_tracks() {
        let english = || vec![audio(1, "eng", "aac", 2)];
        let japanese = || vec![audio(1, "jpn", "aac", 2)];
        let full = || file(10_000, "eng", "film.eng.srt");
        let forced = || file(10_001, "eng", "film.eng.forced.srt");
        let sdh = || file(10_002, "eng", "film.eng.sdh.srt");
        let picture = || SubtitleTrack { kind: SubtitleKind::Picture, ..subtitle(2, "eng", "") };
        let on = settings(&["eng"], &["eng"], SubtitleMode::On);
        let forced_only = foreign_only();
        // Sound, tracks in the film, files beside it, settings, choice.
        for (row, (sound, inside, beside, settings, choice)) in [
            (japanese(), vec![], vec![full(), forced()], &forced_only, Some(10_000)),
            (english(), vec![], vec![full(), forced()], &forced_only, Some(10_001)),
            (english(), vec![], vec![full(), sdh()], &forced_only, None),
            (english(), vec![], vec![sdh(), full()], &on, Some(10_000)),
            (english(), vec![], vec![sdh()], &on, Some(10_002)),
            (japanese(), vec![], vec![file(10_000, "fre", "film.fre.srt")], &forced_only, None),
            // Equal fit: the film's own track, even a picture one next to a text file.
            (japanese(), vec![subtitle(2, "eng", "")], vec![full()], &forced_only, Some(2)),
            (japanese(), vec![picture()], vec![full()], &forced_only, Some(2)),
            (english(), vec![subtitle(2, "eng", "Forced")], vec![forced()], &forced_only, Some(2)),
            // The file fits better.
            (japanese(), vec![subtitle(2, "eng", "SDH")], vec![full()], &forced_only, Some(10_000)),
            (japanese(), vec![subtitle(2, "fre", "")], vec![full()], &forced_only, Some(10_000)),
            (english(), vec![subtitle(2, "eng", "")], vec![forced()], &forced_only, Some(10_001)),
        ]
        .into_iter()
        .enumerate()
        {
            let film = with(sound, inside);
            let found = choose_tracks(&film, &beside, settings, &Saved::default());
            assert_eq!(found.subtitle_id, choice, "row {row}");
        }
    }

    #[test]
    fn a_saved_subtitle_file_wins_while_it_exists() {
        let film = with(vec![audio(1, "jpn", "aac", 2)], vec![subtitle(2, "eng", "")]);
        let french = |id| file(id, "fre", "film.fre.srt");
        let saved = Saved {
            subtitle: Some(SavedSubtitle::picked(Some(10_000), &[french(10_000)])),
            ..Saved::default()
        };
        let choose = |beside: &[ExternalSubtitle]| {
            choose_tracks(&film, beside, &foreign_only(), &saved).subtitle_id
        };
        assert_eq!(choose(&[french(10_000)]), Some(10_000));
        // A new file came first and took the old id.
        let german = file(10_000, "ger", "film.de.srt");
        assert_eq!(choose(&[german.clone(), french(10_001)]), Some(10_001));
        assert_eq!(choose(&[german]), Some(2), "the file is gone, so the rule applies");
        // An id is never trusted for a file, even one saved as a track.
        let saved = Saved { subtitle: Some(SavedSubtitle::Track(10_000)), ..Saved::default() };
        let choice = choose_tracks(&film, &[french(10_000)], &foreign_only(), &saved);
        assert_eq!(choice.subtitle_id, Some(2));
    }

    #[test]
    fn a_file_without_a_language_is_the_viewers_own_when_nothing_else_fits() {
        let sound = |language| vec![audio(1, language, "aac", 2)];
        let plain = || file(10_000, "", "film.srt");
        let forced = || file(10_001, "", "film.forced.srt");
        let forced_only = foreign_only();
        let on = settings(&["eng"], &["eng"], SubtitleMode::On);
        let none = settings(&[], &[], SubtitleMode::On);
        // Sound, tracks in the film, files beside it, settings, choice.
        for (row, (sound, inside, beside, settings, choice)) in [
            (sound("jpn"), vec![], vec![plain()], &forced_only, Some(10_000)),
            (sound("eng"), vec![], vec![plain()], &on, Some(10_000)),
            // English sound needs none by default, except the forced lines.
            (sound("eng"), vec![], vec![plain()], &forced_only, None),
            (sound("eng"), vec![], vec![plain(), forced()], &forced_only, Some(10_001)),
            // Anything that says it is English comes first, inside the film or beside it.
            (sound("jpn"), vec![subtitle(2, "eng", "SDH")], vec![plain()], &forced_only, Some(2)),
            (sound("jpn"), vec![], vec![plain(), file(10_002, "eng", "film.en.srt")], &forced_only, Some(10_002)),
            // French does not fit, and forced lines alone are not enough for Japanese sound.
            (sound("jpn"), vec![subtitle(2, "fre", "")], vec![plain()], &forced_only, Some(10_000)),
            (sound("jpn"), vec![subtitle(2, "eng", "Forced")], vec![plain()], &forced_only, Some(10_000)),
            // A track inside the film with no language stays a guess that is not made.
            (sound("jpn"), vec![subtitle(2, "", "")], vec![], &forced_only, None),
            (sound("eng"), vec![], vec![plain()], &none, None),
        ]
        .into_iter()
        .enumerate()
        {
            let found = choose_tracks(&with(sound, inside), &beside, settings, &Saved::default());
            assert_eq!(found.subtitle_id, choice, "row {row}");
        }
    }

    #[test]
    fn a_film_without_tracks() {
        assert_eq!(pick(&with(vec![], vec![]), &foreign_only()), (None, None));
    }
}
