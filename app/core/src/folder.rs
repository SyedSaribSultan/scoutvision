//! What sits in the same folder: the films before and after, and subtitle files.

use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::language::from_word;
use crate::tracks::{says_forced, says_hearing_impaired};
use crate::library::in_order;
use crate::title::{before_release, is_season, Name};
use crate::{identify, ExternalSubtitle, Neighbour, Neighbours};

/// The same endings as app/ui/src/files.ts.
pub const VIDEO: &[&str] = &[
    "mkv", "mp4", "m4v", "mov", "avi", "webm", "ts", "m2ts", "mts", "mpg", "mpeg", "vob", "wmv", "flv", "ogv",
    "ogm", "3gp", "divx", "asf", "rmvb",
];
pub const SUBTITLES: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup"];

/// What subtitle files from the web are called, before the language and their number.
pub const KEPT: &str = "online";

/// Ids of subtitle files start here, far above the track numbers inside a film.
const FIRST_ID: i64 = 10_000;

/// The films before and after this one. Episodes go by their numbers, and on into the folder of the next season.
/// Anything else goes by its place in the folder, as the library shows it.
pub fn neighbours(path: impl AsRef<Path>) -> Neighbours {
    let path = path.as_ref();
    let Some(folder) = path.parent() else {
        return Neighbours { previous: None, next: None };
    };
    let films = |folder: &Path| files_in(folder).into_iter().filter(|p| is_kind(p, VIDEO) && !is_sample(p));
    let beside: Vec<_> = films(folder).collect();
    let mut series = beside.clone();
    // Only around a season: the folder around any other film may be the whole disk.
    if is_season(folder) {
        let seasons = folders_in(folder.parent().unwrap_or(folder));
        series.extend(seasons.iter().filter(|other| *other != folder && is_season(other)).flat_map(|other| films(other)));
    }
    series.sort_by(|a, b| {
        let episode = |p: &Path| episode_of(&Name::read(p)).map(|e| (e.0, e.1));
        episode(a).cmp(&episode(b)).then_with(|| natural_order(&stem(a), &stem(b)))
    });
    let earlier = series.iter().rev().find(|p| follows(p, path) && is_complete(p));
    let later = series.iter().find(|p| follows(path, p) && is_complete(p));
    let neighbour = |path: Option<&PathBuf>, is_series| Some(Neighbour { film: identify(path?).ok()?, is_series });
    if earlier.is_some() || later.is_some() {
        // Before the first episode comes nothing, whatever else lies in the folder.
        return Neighbours { previous: neighbour(earlier, true), next: neighbour(later, true) };
    }
    let shown: Vec<_> = in_order(beside).into_iter().filter(|p| p == path || is_complete(p)).collect();
    let Some(at) = shown.iter().position(|p| p == path) else {
        return Neighbours { previous: None, next: None };
    };
    let previous = at.checked_sub(1).and_then(|before| shown.get(before));
    Neighbours { previous: neighbour(previous, false), next: neighbour(shown.get(at + 1), false) }
}

/// True when `other` comes later in the same series.
fn follows(current: &Path, other: &Path) -> bool {
    let (a, b) = (Name::read(current), Name::read(other));
    match (episode_of(&a), episode_of(&b)) {
        (Some((season, _, last)), Some((other_season, first, _))) => {
            a.series_key() == b.series_key() && (other_season, first) > (season, last)
        }
        (None, None) => {
            // A sequel is not older than the film before it. Apollo 11 (2019), Apollo 13 (1995).
            let is_older = matches!((a.year, b.year), (Some(a), Some(b)) if b < a);
            !is_older && is_numbered_after(&before_release(&stem(current)), &before_release(&stem(other)))
        }
        _ => false,
    }
}

/// Season, first and last episode.
fn episode_of(name: &Name) -> Option<(u32, u32, u32)> {
    name.episodes.map(|(first, last)| (name.season.unwrap_or(1), first, last))
}

/// "Lecture 9" and "Lecture 10", or "01 - Intro" and "02 - Loops": equal up to a number that grows.
/// Years, picture sizes and codec names are numbers too, so the number has to stand by itself.
fn is_numbered_after(current: &str, other: &str) -> bool {
    let (a, b) = (runs(current), runs(other));
    let Some(at) = a.iter().zip(&b).position(|(x, y)| !x.eq_ignore_ascii_case(y)) else {
        return false;
    };
    let (Ok(x), Ok(y)) = (a[at].parse::<u32>(), b[at].parse::<u32>()) else {
        return false;
    };
    let after = |runs: &[&str]| runs.get(at + 1).map_or("", |r| *r).to_owned();
    let stands_alone = |rest: &str| !rest.starts_with(char::is_alphanumeric);
    if y <= x || a[at].len() > 3 || b[at].len() > 3 {
        return false;
    }
    if !stands_alone(&after(&a)) || !stands_alone(&after(&b)) {
        return false;
    }
    if at == 0 {
        // "01 - Intro", not "12 Angry Men" next to "13 Hours".
        let is_listed = |rest: &str| {
            rest.is_empty() || [" - ", ". ", ") ", "- "].iter().any(|mark| rest.starts_with(mark))
        };
        return a[0].starts_with('0')
            || y == x + 1 && is_listed(&after(&a)) && is_listed(&after(&b));
    }
    let word = a[at - 1].rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or_default();
    word.is_empty()
        || ["e", "ep", "episode", "part", "pt", "cd", "disc", "vol", "chapter", "ch", "lecture", "lesson", "day"]
            .contains(&word.to_lowercase().as_str())
}

/// Splits into runs of digits and runs of anything else: "Part 10b" is "Part ", "10", "b".
fn runs(text: &str) -> Vec<&str> {
    let mut runs = Vec::new();
    let mut start = 0;
    let mut was_digit = None;
    for (at, c) in text.char_indices() {
        let is_digit = c.is_ascii_digit();
        if was_digit.is_some_and(|was| was != is_digit) {
            runs.push(&text[start..at]);
            start = at;
        }
        was_digit = Some(is_digit);
    }
    if start < text.len() {
        runs.push(&text[start..]);
    }
    runs
}

/// Alphabetical, except that numbers go by value: 9 before 10.
pub fn natural_order(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (x, y) = (runs(&a), runs(&b));
    x.iter()
        .zip(&y)
        .map(|(x, y)| match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            _ => x.cmp(y),
        })
        .find(|order| order.is_ne())
        .unwrap_or_else(|| x.len().cmp(&y.len()))
}

/// Subtitle files that belong to a film: beside it, or in a `Subs` folder next to it.
/// The language, forced and hearing-impaired come from the words after the film's name.
pub fn subtitles_beside(path: impl AsRef<Path>) -> Vec<ExternalSubtitle> {
    let path = path.as_ref();
    let Some(folder) = path.parent() else {
        return Vec::new();
    };
    let film = stem(path);
    let beside = files_in(folder);
    let videos: Vec<_> =
        beside.iter().filter(|p| is_kind(p, VIDEO) && !is_sample(p)).map(|p| stem(p)).collect();
    // With "Film.mkv" and "Film.Extended.mkv" in one folder, "Film.Extended.srt" belongs to the second.
    let belongs = |file: &Path| {
        let name = stem(file);
        suffix(&name, &film).is_some()
            && !videos.iter().any(|v| v.len() > film.len() && suffix(&name, v).is_some())
    };
    let mut found: Vec<PathBuf> = beside.iter().filter(|p| belongs(p)).cloned().collect();

    for subs in folders_in(folder) {
        let name = file_name(&subs).to_lowercase();
        if name != "subs" && name != "subtitles" {
            continue;
        }
        // A film alone in its folder owns everything in "Subs". Episodes often get a folder each.
        let is_alone = videos.len() == 1;
        found.extend(files_in(&subs).into_iter().filter(|p| is_alone || belongs(p)));
        found.extend(files_in(&subs.join(&film)));
    }

    let is_index_pair = |p: &Path, other: &str| found.contains(&p.with_extension(other));
    let mut subtitles: Vec<_> = found
        .iter()
        .filter(|p| match extension(p).as_str() {
            // One VobSub track is two files. The engine opens the index and finds the other.
            "sub" => !is_index_pair(p, "idx"),
            "idx" => is_index_pair(p, "sub"),
            other => SUBTITLES.contains(&other),
        })
        .collect();
    subtitles.sort_by(|a, b| natural_order(&a.to_string_lossy(), &b.to_string_lossy()));
    subtitles
        .into_iter()
        .zip(FIRST_ID..)
        .map(|(p, id)| {
            let name = stem(p);
            let words = suffix(&name, &film).unwrap_or(&name);
            ExternalSubtitle {
                id,
                is_forced: says_forced(words),
                is_hearing_impaired: says_hearing_impaired(words),
                path: p.to_string_lossy().into_owned(),
                language: words.split(|c: char| !c.is_alphanumeric()).find_map(from_word),
            }
        })
        .collect()
}

/// Adds the files taken from the web for this film, which lie in a folder of the app under the name `KEPT`.
pub fn with_kept(mut beside: Vec<ExternalSubtitle>, folder: &Path) -> Vec<ExternalSubtitle> {
    beside.extend(subtitles_beside(folder.join(KEPT)));
    // Each list was numbered by itself.
    beside.iter_mut().zip(FIRST_ID..).for_each(|(file, id)| file.id = id);
    beside
}

/// What follows the film's name in another name. None when that name belongs to something else.
fn suffix<'a>(name: &'a str, film: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(film)?;
    (!rest.starts_with(char::is_alphanumeric)).then_some(rest)
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    entries(folder).filter(|p| p.is_file()).collect()
}

fn folders_in(folder: &Path) -> Vec<PathBuf> {
    entries(folder).filter(|p| p.is_dir()).collect()
}

/// Everything in a folder that is not hidden. Nothing when it cannot be read.
fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|e| e.path()).filter(|p| !file_name(p).starts_with('.'))
}

pub(crate) fn is_kind(path: &Path, extensions: &[&str]) -> bool {
    extensions.contains(&extension(path).as_str())
}

/// Samples and trailers say so at the end of the name, or a sample at the start.
/// Not anywhere in it, or "Trailer Park Boys" would never play on.
pub fn is_sample(path: &Path) -> bool {
    let name = stem(path).to_lowercase();
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let first = words.next().unwrap_or_default();
    let last = words.next_back().unwrap_or(first);
    first == "sample" || ["sample", "trailer", "teaser"].contains(&last)
}

/// False for a download that has not finished. Some tools set the full size first and fill it later,
/// so a file that starts with nothing but zeros counts too.
pub(crate) fn is_complete(path: &Path) -> bool {
    let is_marked = ["part", "aria2", "crdownload", "!qB"].iter().any(|ending| {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(ending);
        Path::new(&name).exists()
    });
    let mut start = [0; 64];
    let read = File::open(path).and_then(|mut f| f.read(&mut start));
    !is_marked && read.is_ok_and(|n| start[..n].iter().any(|byte| *byte != 0))
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub(crate) fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn extension(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Film;

    fn folder(names: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        folder
    }

    /// The next one of the same series.
    fn next_film(path: impl AsRef<Path>) -> Option<Film> {
        neighbours(path).next.filter(|next| next.is_series).map(|next| next.film)
    }

    /// The names before and after. Unrelated films are in brackets.
    fn around(folder: &Path, name: &str) -> (String, String) {
        let name_of = |film: Option<Neighbour>| {
            film.map_or("none".into(), |Neighbour { film, is_series }| {
                let name = stem(Path::new(&film.path));
                if is_series { name } else { format!("({name})") }
            })
        };
        let Neighbours { previous, next } = neighbours(folder.join(name));
        (name_of(previous), name_of(next))
    }

    #[test]
    fn films_before_and_after() {
        let folder = folder(&[
            "Alien.mkv", "Brazil.mkv", "Heat.mkv.part", "Heat.mkv", "Jaws.mkv", "Jaws.trailer.mkv", "Zodiac.srt",
            "Show/Season 1/Show.S01E01.mkv", "Show/Season 1/Show.S01E02.mkv", "Show/Season 1/Show.S01E10.mkv",
            "Show/Season 2/Show.S02E01.mkv", "Show/Extras/Show.S02E02.mkv", "Alone/Film.mkv",
            "Mixed/Brazil.mkv", "Mixed/Show.S01E01.mkv", "Mixed/Show.S01E02.mkv", "Mixed/Zodiac.mkv",
        ]);
        for (name, before, after) in [
            ("Alien.mkv", "none", "(Brazil)"),
            ("Brazil.mkv", "(Alien)", "(Jaws)"),
            ("Jaws.mkv", "(Brazil)", "none"),
            ("Show/Season 1/Show.S01E01.mkv", "none", "Show.S01E02"),
            ("Show/Season 1/Show.S01E02.mkv", "Show.S01E01", "Show.S01E10"),
            ("Show/Season 1/Show.S01E10.mkv", "Show.S01E02", "Show.S02E01"),
            ("Show/Season 2/Show.S02E01.mkv", "Show.S01E10", "none"),
            ("Mixed/Show.S01E01.mkv", "none", "Show.S01E02"),
            ("Mixed/Show.S01E02.mkv", "Show.S01E01", "none"),
            ("Mixed/Zodiac.mkv", "(Show.S01E02)", "none"),
            ("Alone/Film.mkv", "none", "none"),
            ("Gone.mkv", "none", "none"),
        ] {
            assert_eq!(around(folder.path(), name), (before.into(), after.into()), "{name}");
        }
    }

    #[test]
    fn seasons_side_by_side_play_on() {
        let folder = folder(&[
            "Show - Season 01 1080p/Show.S01E01.mkv", "Show - Season 02 1080p/Show.S02E01.mkv",
            "Other - Season 01/Other.S01E02.mkv",
        ]);
        let (first, second) = ("Show - Season 01 1080p/Show.S01E01.mkv", "Show - Season 02 1080p/Show.S02E01.mkv");
        assert_eq!(around(folder.path(), first), ("none".into(), "Show.S02E01".into()));
        assert_eq!(around(folder.path(), second), ("Show.S01E01".into(), "none".into()));
    }

    /// Checks the whole chain from the first name on, among other files that must never be offered.
    fn check_chain(chain: &[&str], others: &[&str]) {
        let folder = folder(&[chain, others].concat());
        for (at, name) in chain.iter().enumerate() {
            let next = next_film(folder.path().join(name)).map(|f| file_name(Path::new(&f.path)));
            assert_eq!(next.as_deref(), chain.get(at + 1).copied(), "after {name}");
        }
    }

    #[test]
    fn episodes_play_in_natural_order() {
        check_chain(
            &["Show.S01E08.mkv", "Show.S01E09.1080p.mkv", "show s01e10.mkv", "Show.S02E01.mp4"],
            &[
                "Show.S01E11.mkv.part",
                "Show.S01E12.mkv.!qB",
                "Show.S01E13.mkv.crdownload",
                ".Show.S01E14.mkv",
                "Show.S01E15.sample.mkv",
                "Show.S01E16.srt",
                "Other.S01E09.mkv",
                "Show.S03E01.trailer.mkv",
            ],
        );
        check_chain(&["Show.S01E01E02.mkv", "Show.S01E03.mkv"], &[]);
        check_chain(&["Trailer Park Boys S01E01.mkv", "Trailer Park Boys S01E02.mkv"], &[]);
        check_chain(&["S01E01.mkv", "S01E02.mkv"], &[]);
    }

    #[test]
    fn numbered_files_play_on() {
        check_chain(&["Lecture 8 - Lists.mp4", "Lecture 9 - Trees.mp4", "Lecture 10 - Graphs.mp4"], &["Notes.mp4"]);
        check_chain(&["01 - Intro.mp4", "02 - Loops.mp4", "10 - End.mp4"], &["Bonus.mp4"]);
        check_chain(&["9. Intro.mp4", "10. Loops.mp4"], &[]);
        check_chain(&["Film.Part1.mkv", "Film.Part2.mkv"], &[]);
    }

    #[test]
    fn unrelated_films_do_not_chain() {
        let names = [
            "Doctor Strange in the Multiverse of Madness (2022) (2160p BluRay x265 10bit HDR Tigole).mkv",
            "Dune.Part.Two.2024.REPACK.4K.HDR.DV.2160p.BDRemux Ita Eng x265-NAHOMkv.mkv",
            "Eternals.2021.REPACK.2160p.WEB-DL.DDP5.1.Atmos.HDR.HEVC-EVO.mkv",
            "Shang-Chi and the Legend of the Ten Rings (2021) 2160p 4K UHD HDR10 DV Blu-ray REMUX Dual Audio [Hindi + English] ESub ~ RemuxDoc.mkv",
            "Spider-Man - No Way Home (2021) (2160p BluRay x265 10bit HDR Tigole).mkv",
            "Spider-Man Far from Home 2019 2160p UHD BDRip HEVC 10bit DV HDR TrueHD.7.1 Atmos MUSHR00M.mkv",
            "Spider-Man.Homecoming.2017.2160p.UHD.BluRay.REMUX.DV.P7.HDR.MULTi[Ben The Men].mkv",
            "What.If.S01E09.The.Watcher.Broke.His.Oath.2160p.mkv",
            "Moon.Knight.S01E01.The.Goldfish.Problem.2160p.mkv",
            "12 Angry Men (1957).mkv",
            "13 Hours (2016).mkv",
            "12 Monkeys.mkv",
            "13 Assassins.mkv",
            "Apollo 11 (2019).mkv",
            "Apollo 13 (1995).mkv",
            "Dune 1984.mkv",
            "Dune 2021.mkv",
            "Film.720p.mkv",
            "Film.1080p.mkv",
            "Clip x264.mkv",
            "Clip x265.mkv",
            "IMG_2041.MOV",
            "IMG_2042.MOV",
        ];
        let folder = folder(&names);
        for name in names {
            assert_eq!(next_film(folder.path().join(name)), None, "{name}");
        }
    }

    #[test]
    fn unfinished_downloads_are_passed_over() {
        let folder = folder(&["Show.S01E01.mkv", "Show.S01E03.mkv", "Show.S01E03.mkv.part", "Show.S01E05.mkv"]);
        fs::write(folder.path().join("Show.S01E02.mkv"), [0; 1000]).unwrap();
        fs::write(folder.path().join("Show.S01E04.mkv"), []).unwrap();
        let next = next_film(folder.path().join("Show.S01E01.mkv")).unwrap();
        assert_eq!(next.subtitle.as_deref(), Some("Season 1, episode 5"));
    }

    fn beside(files: &[&str], film: &str) -> Vec<(String, Option<String>)> {
        let folder = folder(files);
        let root = format!("{}/", folder.path().display());
        subtitles_beside(folder.path().join(film))
            .into_iter()
            .map(|s| (s.path.strip_prefix(&root).unwrap().to_owned(), s.language))
            .collect()
    }

    fn row(path: &str, language: &str) -> (String, Option<String>) {
        (path.into(), (!language.is_empty()).then(|| language.into()))
    }

    #[test]
    fn subtitles_with_the_same_name() {
        let files = [
            "Film.mkv", "Film.srt", "Film.en.srt", "Film.eng.forced.ass", "Film.pt-BR.vtt", "Film.Spanish.sup",
            "Film.ger.idx", "Film.ger.sub", "Film.sub", "Film.fr.idx", "Film2.srt", "Other.en.srt",
            "Film.txt", ".Film.en.srt", "Film.Extended.mkv", "Film.Extended.en.srt", "Film.sdh.SRT",
        ];
        assert_eq!(
            beside(&files, "Film.mkv"),
            [
                row("Film.en.srt", "eng"),
                row("Film.eng.forced.ass", "eng"),
                row("Film.ger.idx", "deu"),
                row("Film.pt-BR.vtt", "por"),
                row("Film.sdh.SRT", ""),
                row("Film.Spanish.sup", "spa"),
                row("Film.srt", ""),
                row("Film.sub", ""),
            ]
        );
        assert_eq!(beside(&files, "Film.Extended.mkv"), [row("Film.Extended.en.srt", "eng")]);
    }

    #[test]
    fn subtitle_files_say_what_they_are() {
        // A film whose own name holds such a word, to see that only the rest of the name counts.
        let film = "Forced.CC.2020";
        let files = ["", ".en", ".en.forced", ".en.FRC", ".en.SDH", ".eng.cc", ".fr.Forced.sdh"];
        let names: Vec<_> = files.iter().map(|f| format!("{film}{f}.srt")).collect();
        let video = format!("{film}.mkv");
        let folder = folder(&[&names.iter().map(String::as_str).collect::<Vec<_>>()[..], &[&video]].concat());
        let found = subtitles_beside(folder.path().join(&video));
        let ids: Vec<_> = found.iter().map(|s| s.id).collect();
        assert_eq!(ids, (10_000..10_007).collect::<Vec<_>>());
        for (ending, language, is_forced, is_hearing_impaired) in [
            ("", None, false, false),
            (".en", Some("eng"), false, false),
            (".en.forced", Some("eng"), true, false),
            (".en.FRC", Some("eng"), true, false),
            (".en.SDH", Some("eng"), false, true),
            (".eng.cc", Some("eng"), false, true),
            (".fr.Forced.sdh", Some("fra"), true, true),
        ] {
            let name = format!("/{film}{ending}.srt");
            let s = found.iter().find(|s| s.path.ends_with(&name)).unwrap();
            assert_eq!(
                (s.language.as_deref(), s.is_forced, s.is_hearing_impaired),
                (language, is_forced, is_hearing_impaired),
                "{name}"
            );
        }
    }

    #[test]
    fn files_from_the_web_join_those_beside() {
        let folder = folder(&["Film.mkv", "Film.en.srt", "kept/online.urd.os7.srt", "kept/online.eng.sdh.sv1.srt", "kept/online.eng.sv2.part"]);
        let all = with_kept(subtitles_beside(folder.path().join("Film.mkv")), &folder.path().join("kept"));
        let seen: Vec<_> = all.iter().map(|s| (s.id, s.language.as_deref(), s.is_hearing_impaired)).collect();
        assert_eq!(seen, [(10_000, Some("eng"), false), (10_001, Some("eng"), true), (10_002, Some("urd"), false)]);
        assert_eq!(with_kept(vec![], Path::new("/nowhere")), []);
    }

    #[test]
    fn subtitles_in_a_subs_folder() {
        assert_eq!(
            beside(&["Film.mkv", "Subs/2_English.srt", "Subs/Film.fre.srt", "Subs/readme.txt"], "Film.mkv"),
            [row("Subs/2_English.srt", "eng"), row("Subs/Film.fre.srt", "fra")]
        );
        let series = [
            "Show.S01E01.mkv", "Show.S01E02.mkv", "subs/Show.S01E01.en.srt", "subs/Show.S01E02.en.srt",
            "subs/Show.S01E02/3_German.srt",
        ];
        assert_eq!(beside(&series, "Show.S01E01.mkv"), [row("subs/Show.S01E01.en.srt", "eng")]);
        assert_eq!(
            beside(&series, "Show.S01E02.mkv"),
            [row("subs/Show.S01E02.en.srt", "eng"), row("subs/Show.S01E02/3_German.srt", "deu")]
        );
    }

    #[test]
    fn a_folder_that_is_gone() {
        assert_eq!(next_film("/nowhere/Show.S01E01.mkv"), None);
        assert_eq!(subtitles_beside("/nowhere/Show.S01E01.mkv"), []);
    }
}
