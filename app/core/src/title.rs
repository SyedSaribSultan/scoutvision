//! Reads a file name: title, year, season, episode.
//!
//! The `hunch` crate was tried first. It reads "Dune.Part.Two" as "Dune" and
//! "Spider-Man - No Way Home" as "Spider-Man", so this small reader does the work.

use std::path::Path;
use std::sync::LazyLock;
use std::time::SystemTime;

use regex::Regex;

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).expect("a valid pattern"));
    };
}

// Where the release details start. Words that could sit in a title count only in capitals.
pattern!(
    RELEASE,
    r"(?x)
    \b(?i:\d{3,4}[pi] | 4k | uhd | hdr10\+? | blu-?ray | b[dr]rip | bdremux | remux | web-?dl | web-?rip
        | hdtv | dvdrip | [xh][\ .]?26[45] | hevc | xvid | (?:8|10)[\ .-]?bit | ddp[\ .]?\d | aac[\ .]?\d
        | truehd)\b
    | \b(?:HDR | DV | WEB | REPACK | PROPER | INTERNAL | COMPLETE | MULTi | AMZN | NF | DSNP | HMAX
        | AAC | AC3 | DTS | DDP)\b"
);
pattern!(SEASON_EPISODE, r"(?i)\bS(\d{1,2})[ .-]*E(\d{1,3})(?:[ .-]*E(\d{1,3}))*\b");
pattern!(CROSS_EPISODE, r"(?i)\b(\d{1,2})x(\d{2,3})\b");
pattern!(WORD_EPISODE, r"(?i)\b(?:Season[ .]*(\d{1,2})[ .,-]*)?(?:Episode|Ep)[ .]*(\d{1,3})\b");
// Anime style: "[Group] Show - 09 (1080p)".
pattern!(DASH_EPISODE, r" - (\d{2,3})(?:v\d)?\s*(?:$|[\[(])");
pattern!(GROUP, r"^\[[^\]]*\]\s*");
pattern!(YEAR, r"\b(?:19|20)\d\d\b");
pattern!(DATE, r"^\d{4}[ .-]\d{1,2}[ .-]\d{1,2}\b");
pattern!(SEASON, r"(?i)\b(?:Season|Series)[ .]*(\d{1,2})\b|\bS(\d{1,2})\b");
pattern!(PLAIN_EPISODE_TITLE, r"(?i)^(?:Episode|Ep)\.? ?\d+$");

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Name {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    /// First and last episode in the file, nearly always the same.
    pub episodes: Option<(u32, u32)>,
    pub episode_title: Option<String>,
}

impl Name {
    /// Reads a file name. A file called only "S01E02" takes its title from the folder.
    pub fn read(path: &Path) -> Name {
        let stem = text(path.file_stem());
        let mut name = read_stem(&stem);
        if name.title.is_empty() && name.episodes.is_some() {
            if let Some(folder) = path.parent() {
                let (title, season) = read_folder(folder);
                name.title = title;
                name.season = name.season.or(season);
            }
        }
        if name.title.is_empty() {
            name.title = clean(&stem);
        }
        if name.title.is_empty() {
            name.title = stem;
        }
        name
    }

    /// The second line under the title.
    pub fn subtitle(&self) -> Option<String> {
        let Some((first, last)) = self.episodes else {
            return self.year.map(|y| y.to_string());
        };
        let mut line = match self.season {
            Some(season) => format!("Season {season}, episode"),
            None => "Episode".into(),
        };
        line += &match last {
            _ if last == first => format!(" {first}"),
            _ if last == first + 1 => format!("s {first} and {last}"),
            _ => format!("s {first} to {last}"),
        };
        if let Some(title) = &self.episode_title {
            line += &format!(": {title}");
        }
        Some(line)
    }

    /// Two files of one series give the same key, however the name is written.
    pub fn series_key(&self) -> String {
        self.title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    }
}

/// A folder's readable name, and its season or year.
pub fn folder_name(folder: &Path) -> (String, Option<String>) {
    let raw = text(folder.file_name());
    let head = before_release(&raw);
    let head = GROUP.replace(&head, "");
    if let Some(found) = SEASON.captures(&head) {
        let season: Option<u32> = found.get(1).or(found.get(2)).and_then(|m| m.as_str().parse().ok());
        let season = season.map(|n| format!("Season {n}"));
        let title = split_year(&head[..found.get(0).map_or(0, |m| m.start())]).0;
        if let Some(season) = season {
            // "Season 1" inside the folder of its series needs no more than that.
            return if title.is_empty() { (season, None) } else { (title, Some(season)) };
        }
    }
    let (title, year) = split_year(&head);
    if title.is_empty() { (raw, None) } else { (title, year.map(|y| y.to_string())) }
}

/// True for "Season 2", and for "Show - Season 02 (1080p)".
pub fn is_season(folder: &Path) -> bool {
    read_folder(folder).1.is_some()
}

/// The part of a file name before the release details.
pub fn before_release(stem: &str) -> String {
    let stem = stem.replace('_', " ");
    let end = RELEASE.find_iter(&stem).map(|m| m.start()).find(|start| *start > 0);
    stem[..end.unwrap_or(stem.len())].to_owned()
}

fn read_stem(stem: &str) -> Name {
    let head = before_release(stem);
    let head = GROUP.replace(&head, "");
    if let Some(found) = find_episode(&head) {
        let (title, year) = split_year(&head[..found.start]);
        let episode_title = clean(&head[found.end..]);
        let is_real = !episode_title.is_empty() && !PLAIN_EPISODE_TITLE.is_match(&episode_title);
        return Name {
            title,
            year,
            season: found.season,
            episodes: Some(found.episodes),
            episode_title: is_real.then_some(episode_title),
        };
    }
    let (title, year) = split_year(&head);
    Name { title, year, ..Name::default() }
}

struct Episode {
    start: usize,
    end: usize,
    season: Option<u32>,
    episodes: (u32, u32),
}

fn find_episode(head: &str) -> Option<Episode> {
    let read = |pattern: &Regex, season: Option<usize>, first: usize, last: usize| {
        let found = pattern.captures(head)?;
        let number = |group: usize| found.get(group).and_then(|m| m.as_str().parse::<u32>().ok());
        let first = number(first)?;
        let whole = found.get(0)?;
        Some(Episode {
            start: whole.start(),
            end: whole.end(),
            season: season.and_then(number),
            episodes: (first, number(last).unwrap_or(first).max(first)),
        })
    };
    read(&SEASON_EPISODE, Some(1), 2, 3)
        .or_else(|| read(&CROSS_EPISODE, Some(1), 2, 2))
        .or_else(|| read(&WORD_EPISODE, Some(1), 2, 2))
        .or_else(|| read(&DASH_EPISODE, None, 1, 1))
}

/// Cuts at the year. A year at the very start is the title itself, as in "1917" and "2012".
fn split_year(head: &str) -> (String, Option<u32>) {
    let next_year = 1971 + SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() / 31_556_952);
    let year = YEAR
        .find_iter(head)
        .filter(|m| !clean(&head[..m.start()]).is_empty() && !DATE.is_match(&head[m.start()..]))
        .filter(|m| m.as_str().parse::<u64>().is_ok_and(|y| y <= next_year))
        .last();
    match year {
        Some(m) => (clean(&head[..m.start()]), m.as_str().parse().ok()),
        None => (clean(head), None),
    }
}

/// The series a folder is named after. A folder called "Season 2" sits inside the one with the name.
fn read_folder(folder: &Path) -> (String, Option<u32>) {
    let name = before_release(&text(folder.file_name()));
    let Some(found) = SEASON.captures(&name) else {
        return (split_year(&name).0, None);
    };
    let season = found.get(1).or(found.get(2)).and_then(|m| m.as_str().parse().ok());
    let title = split_year(&name[..found.get(0).map_or(0, |m| m.start())]).0;
    if title.is_empty() {
        let parent = folder.parent().and_then(Path::file_name);
        return (split_year(&before_release(&text(parent))).0, season);
    }
    (title, season)
}

/// Dots are spaces only when the name has no real spaces.
fn clean(piece: &str) -> String {
    let piece = piece.trim();
    let spaced = if piece.contains(' ') { piece.to_owned() } else { piece.replace('.', " ") };
    let words: Vec<_> = spaced.split_whitespace().collect();
    words.join(" ").trim_matches([' ', '-', '~', '(', '[', '{', ',']).trim_start_matches([')', ']', '.']).trim().to_owned()
}

fn text(name: Option<&std::ffi::OsStr>) -> String {
    name.unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(path: &str, title: &str, subtitle: Option<&str>) {
        let name = Name::read(Path::new(path));
        assert_eq!((name.title.as_str(), name.subtitle().as_deref()), (title, subtitle), "{path}");
    }

    #[test]
    fn real_names() {
        for (path, title, subtitle) in [
            (
                "Doctor Strange in the Multiverse of Madness (2022) (2160p BluRay x265 10bit HDR Tigole).mkv",
                "Doctor Strange in the Multiverse of Madness",
                "2022",
            ),
            (
                "Dune.Part.Two.2024.REPACK.4K.HDR.DV.2160p.BDRemux Ita Eng x265-NAHOMkv.mkv",
                "Dune Part Two",
                "2024",
            ),
            ("Eternals.2021.REPACK.2160p.WEB-DL.DDP5.1.Atmos.HDR.HEVC-EVO.mkv", "Eternals", "2021"),
            (
                "Loki - S01.E02 - The Variant 2160p UHD BDRip DV HDR10 x265 TrueHD Atmos 7.1 Kira [SEV].mkv",
                "Loki",
                "Season 1, episode 2: The Variant",
            ),
            (
                "Loki - S01.E06 - For All Time. Always. 2160p UHD BDRip DV HDR10 x265 TrueHD Atmos 7.1 Kira [SEV].mkv",
                "Loki",
                "Season 1, episode 6: For All Time. Always.",
            ),
            (
                "What.If.S01E02.T’Challa.Became.a.Star-Lord.2160p.10bit.DSNP.WEB-DL.DDP5.1.HEVC-Vyndros.mkv",
                "What If",
                "Season 1, episode 2: T’Challa Became a Star-Lord",
            ),
            (
                "Moon.Knight.S01E03.The.Friendly.Type.2160p.10bit.DSNP.WEB-DL.DDP5.1.HEVC-Vyndros.mkv",
                "Moon Knight",
                "Season 1, episode 3: The Friendly Type",
            ),
            (
                "Shang-Chi and the Legend of the Ten Rings (2021) 2160p 4K UHD HDR10 DV Blu-ray REMUX Dual Audio [Hindi + English] ESub ~ RemuxDoc.mkv",
                "Shang-Chi and the Legend of the Ten Rings",
                "2021",
            ),
            (
                "Spider-Man - No Way Home (2021) (2160p BluRay x265 10bit HDR Tigole).mkv",
                "Spider-Man - No Way Home",
                "2021",
            ),
            (
                "Spider-Man Far from Home 2019 2160p UHD BDRip HEVC 10bit DV HDR TrueHD.7.1 Atmos MUSHR00M.mkv",
                "Spider-Man Far from Home",
                "2019",
            ),
            (
                "Spider-Man.Homecoming.2017.2160p.UHD.BluRay.REMUX.DV.P7.HDR.MULTi[Ben The Men].mkv",
                "Spider-Man Homecoming",
                "2017",
            ),
            (
                "WandaVision.S01E01.2160p.WEB-DL.DDP5.1.Atmos.HDR.x265-TOMMY.mkv",
                "WandaVision",
                "Season 1, episode 1",
            ),
            (
                "WandaVision.S01E05.Episode.5.HDR.2160p.WEB-DL.DDP.5.1.x265-TOMMY.mkv",
                "WandaVision",
                "Season 1, episode 5",
            ),
            (
                "WandaVision.S01E06.All-New.Halloween.Spooktacular.HDR.2160p.WEB-DL.DDP.5.1.x265-TOMMY.mkv",
                "WandaVision",
                "Season 1, episode 6: All-New Halloween Spooktacular",
            ),
            ("WandaVision.S01E09.HDR.2160p.WEB-DL.DDP.5.1.x265-TOMMY.mkv", "WandaVision", "Season 1, episode 9"),
        ] {
            check(path, title, Some(subtitle));
        }
    }

    #[test]
    fn names_that_look_like_something_else() {
        check("film.mkv", "film", None);
        check("IMG_2041.MOV", "IMG 2041", None);
        check("01 - Intro.mp4", "01 - Intro", None);
        check("Lecture 03 - Pointers.mp4", "Lecture 03 - Pointers", None);
        check("Blade Runner 2049.mkv", "Blade Runner 2049", None);
        check("Blade.Runner.2049.2017.1080p.mkv", "Blade Runner 2049", Some("2017"));
        check("2001.A.Space.Odyssey.1968.2160p.mkv", "2001 A Space Odyssey", Some("1968"));
        check("1917.2019.1080p.BluRay.mkv", "1917", Some("2019"));
        check("1917.mkv", "1917", None);
        check("Charlotte's Web (2006).mkv", "Charlotte's Web", Some("2006"));
        check("Mr. & Mrs. Smith (2005).mkv", "Mr. & Mrs. Smith", Some("2005"));
        check("Amélie.2001.mkv", "Amélie", Some("2001"));
        check("Screen Recording 2026-12-22 at 14.39.10.mov", "Screen Recording 2026-12-22 at 14.39.10", None);
        check("1080p.mkv", "1080p", None);
        check("[].mkv", "[]", None);
    }

    #[test]
    fn episodes_written_other_ways() {
        check("The.Office.US.S02E03E04.1080p.mkv", "The Office US", Some("Season 2, episodes 3 and 4"));
        check("Show S01E01-E03.mkv", "Show", Some("Season 1, episodes 1 to 3"));
        check("Attack on Titan - 1x05 - First Battle.mkv", "Attack on Titan", Some("Season 1, episode 5: First Battle"));
        check("[SubsPlease] Frieren - 09 (1080p) [ABCD1234].mkv", "Frieren", Some("Episode 9"));
        check("Doctor Who (2005) - S04E13 - Journey's End.mkv", "Doctor Who", Some("Season 4, episode 13: Journey's End"));
        check("Planet_Earth_s01e02_Mountains.mkv", "Planet Earth", Some("Season 1, episode 2: Mountains"));
        check("Cosmos Season 1 Episode 4.mp4", "Cosmos", Some("Season 1, episode 4"));
    }

    #[test]
    fn a_bare_episode_takes_its_title_from_the_folder() {
        check("/v/Loki - Season 01 [2021] 2160p UHD/S01E02.mkv", "Loki", Some("Season 1, episode 2"));
        check("/v/The Wire/Season 2/Episode 5.mkv", "The Wire", Some("Season 2, episode 5"));
        check("/v/WandaVision.S01.COMPLETE.HDR/S01E03.mkv", "WandaVision", Some("Season 1, episode 3"));
    }
}
