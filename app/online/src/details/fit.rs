//! Decides whether an answer is about the film on the disk.

use super::{Asked, Entry};

/// A film may run a little shorter than its source says, and an extended cut a good deal longer.
const FILM: std::ops::RangeInclusive<f64> = 0.85..=1.35;
/// Television counts the advertisements, and first and last episodes are often long.
const EPISODE: std::ops::RangeInclusive<f64> = 0.5..=1.6;

pub enum Choice {
    One(Box<Entry>),
    /// There are films of that name, but which one it is cannot be told.
    Several,
    None,
}

pub fn choose(asked: &Asked, entries: Vec<Entry>) -> Choice {
    let named: Vec<Entry> = entries.into_iter().filter(|entry| title(asked, entry)).collect();
    if named.is_empty() {
        return Choice::None;
    }
    let is_series = asked.episodes.is_some();
    let mut fitting: Vec<Entry> = named.into_iter().filter(|entry| if is_series { series(asked, entry) } else { film(asked, entry) }).collect();
    if fitting.len() > 1 && asked.year.is_some() && fitting.iter().filter(|entry| entry.year == asked.year).count() == 1 {
        fitting.retain(|entry| entry.year == asked.year);
    }
    match fitting.len() {
        1 => Choice::One(Box::new(fitting.remove(0))),
        _ => Choice::Several,
    }
}

fn film(asked: &Asked, entry: &Entry) -> bool {
    // The first showing at a festival is often a year before the cinemas.
    let year = asked.year.zip(entry.year).map(|(a, b)| a.abs_diff(b) <= 1);
    let length = length(asked, entry);
    year != Some(false) && length != Some(false) && (year.is_some() || length.is_some())
}

fn series(asked: &Asked, entry: &Entry) -> bool {
    // The year in the name of an episode may be that of its season.
    let year = asked.year.zip(entry.year).is_none_or(|(asked, first)| first <= asked + 1);
    let is_special = asked.season == Some(0);
    year && length(asked, entry) != Some(false) && (is_special || entry.episode(asked).is_some())
}

/// Whether the lengths agree. None when one of them is unknown.
pub fn length(asked: &Asked, entry: &Entry) -> Option<bool> {
    if asked.seconds <= 0.0 {
        return None;
    }
    let minutes = asked.seconds / 60.0;
    let Some((first, last)) = asked.episodes else {
        return entry.minutes.map(|length| FILM.contains(&(minutes / length)));
    };
    let length = entry.episode(asked)?.minutes.or(entry.minutes)?;
    let count = f64::from(last.saturating_sub(first) + 1);
    Some(EPISODE.contains(&(minutes / count / length)))
}

fn title(asked: &Asked, entry: &Entry) -> bool {
    let wanted = plain(&asked.title);
    std::iter::once(&entry.title).chain(&entry.names).any(|name| plain(name) == wanted)
}

/// A title without anything people write differently: "Spider-Man" and "spiderman", "Part Two" and "Part II".
pub fn plain(title: &str) -> String {
    let title = title.to_lowercase().replace('&', " and ").replace(['\'', '’', '.'], "");
    let words: Vec<&str> = title.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let is_article = words.len() > 1 && ["the", "a", "an"].contains(&words[0]);
    let words = &words[usize::from(is_article)..];
    let number = |(at, word): (usize, &&str)| match *word {
        _ if at == 0 => None,
        "ii" | "two" => Some("2"),
        "iii" | "three" => Some("3"),
        "iv" | "four" => Some("4"),
        "v" | "five" => Some("5"),
        "vi" | "six" => Some("6"),
        "vii" | "seven" => Some("7"),
        "viii" | "eight" => Some("8"),
        "ix" | "nine" => Some("9"),
        _ => None,
    };
    words.iter().enumerate().flat_map(|(at, word)| number((at, word)).unwrap_or(word).chars()).map(without_accent).collect()
}

fn without_accent(letter: char) -> char {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' | 'ı' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'š' | 'ś' | 'ş' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ł' => 'l',
        'ğ' => 'g',
        'ř' => 'r',
        other => other,
    }
}

/// The first sentences of a longer text, whole ones only.
pub fn beginning(story: &str, most: usize) -> String {
    let story = story.lines().next().unwrap_or_default().trim();
    if story.chars().count() <= most {
        return story.to_owned();
    }
    let mut end = None;
    let mut before = ' ';
    for (count, (at, letter)) in story.char_indices().enumerate() {
        // "J. R. R. Tolkien" has full stops too, but after capitals.
        if letter == '.' && (before.is_lowercase() || before.is_numeric() || before == ')') && story[at + 1..].starts_with(' ') {
            end = Some(at + 1);
        }
        if count >= most && end.is_some() {
            break;
        }
        before = letter;
    }
    story[..end.unwrap_or(story.len())].to_owned()
}
