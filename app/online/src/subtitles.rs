//! Subtitles from the web.
//!
//! Episodes come from Subvault, a free service that wants no key. It learns the name of the series, the numbers of
//! the season and the episode, and the languages. Films come from OpenSubtitles, and episodes Subvault does not
//! have. OpenSubtitles gives every app a key of its own, and also learns the fingerprint and the year of the film.
//! Neither learns the file's name. How well a file fits its release is judged here.

use std::cmp::Reverse;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::iter;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8};
use reqwest::{redirect::Policy, Client, RequestBuilder, Response, StatusCode, Url};
use scoutvision_core::{canonical, two_letters, Film, FoundSubtitle, Name, SubtitleFit, SubtitleSource, SubtitleTrouble as Trouble, KEPT};
use serde::de::DeserializeOwned;
use serde::Deserialize;

/// Says what is calling, and nothing about who.
const AGENT: &str = "VideoPlayer v1.0";
const PATIENCE: Duration = Duration::from_secs(20);
/// A long film with styled subtitles stays far below this.
const LARGEST: usize = 4 * 1024 * 1024;
/// More than this in one language is not a choice any more.
const EACH: usize = 6;
/// Each language is a question of its own.
const LANGUAGES: usize = 4;
/// So many entries of the same series are asked.
const LISTED: usize = 4;

pub struct Sources {
    client: Client,
    subvault: Url,
    open_subtitles: Url,
    key: Option<String>,
}

/// What to look for.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    title: String,
    year: Option<u32>,
    /// Season and episode.
    episode: Option<(u32, u32)>,
    /// ISO codes, the viewer's first language first.
    languages: Vec<String>,
    /// None for a film that is still arriving.
    file: Option<PathBuf>,
}

/// A subtitle file that can be taken, and how to get it.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub found: FoundSubtitle,
    get: Get,
}

#[derive(Debug, Clone, PartialEq)]
enum Get {
    Address(Url),
    /// The number OpenSubtitles knows it by. An address for it counts against the day's free ones.
    Number(i64),
}

/// A subtitle file as plain text, with the ending it should have.
#[derive(Debug, PartialEq)]
pub struct Words {
    pub text: String,
    pub ending: &'static str,
}

impl Wanted {
    pub fn new(film: &Film, languages: &[String], is_here: bool) -> Wanted {
        // The two lines the viewer sees hold everything, also for a film whose file is not here.
        // Of a file with two episodes, "episodes 1 and 2", the first one counts.
        let detail = film.subtitle.as_deref().unwrap_or_default().replacen("episodes", "episode", 1);
        let name = Name::read(Path::new(&format!("{} {detail}.mkv", film.title)));
        let mut codes: Vec<String> = vec![];
        for code in languages.iter().filter_map(|language| canonical(language)) {
            if !codes.contains(&code) && codes.len() < LANGUAGES {
                codes.push(code);
            }
        }
        Wanted {
            title: name.title,
            year: name.year,
            episode: name.episodes.map(|(first, _)| (name.season.unwrap_or(1), first)),
            languages: codes,
            file: is_here.then(|| PathBuf::from(&film.path)),
        }
    }
}

impl Sources {
    pub fn new(key: Option<String>) -> Sources {
        Self::at("https://api.gestdown.info", "https://api.opensubtitles.com/api/v1", key)
    }

    fn at(subvault: &str, open_subtitles: &str, key: Option<String>) -> Sources {
        let client = Client::builder().user_agent(AGENT).timeout(PATIENCE).redirect(Policy::limited(4));
        // Only the tests have a service without encryption.
        let client = client.https_only(open_subtitles.starts_with("https:")).build().expect("a client without special wishes");
        let address = |text: &str| Url::parse(text).expect("a fixed address");
        Sources { client, subvault: address(subvault), open_subtitles: address(open_subtitles), key }
    }

    /// The best match first, in the order of the viewer's languages.
    pub async fn find(&self, wanted: &Wanted) -> Result<(SubtitleSource, Vec<Offer>), Trouble> {
        if let Some((season, episode)) = wanted.episode {
            let offers = self.ask_subvault(wanted, season, episode).await;
            if self.key.is_none() || offers.as_ref().is_ok_and(|offers| !offers.is_empty()) {
                return Ok((SubtitleSource::Subvault, offers?));
            }
        }
        Ok((SubtitleSource::OpenSubtitles, self.ask_open_subtitles(wanted).await?))
    }

    async fn ask_subvault(&self, wanted: &Wanted, season: u32, episode: u32) -> Result<Vec<Offer>, Trouble> {
        #[derive(Deserialize)]
        struct Shows {
            shows: Vec<Show>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Show {
            id: String,
            name: String,
            /// The series' number at TheTVDB.
            tv_db_id: Option<u64>,
            #[serde(default)]
            seasons: Vec<u32>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            matching_subtitles: Vec<Entry>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Entry {
            subtitle_id: String,
            version: Option<String>,
            completed: bool,
            hearing_impaired: bool,
            download_uri: String,
            #[serde(default)]
            download_count: u64,
        }

        // It refuses shorter names.
        if wanted.title.chars().count() < 3 {
            return Ok(vec![]);
        }
        let Some(shows) = self.subvault::<Shows>(&["shows", "search", &wanted.title]).await? else { return Ok(vec![]) };
        let name = plain(&wanted.title);
        let has_season = |show: &&Show| show.seasons.contains(&season);
        // "The Office" is also "The Office (US)", but "Dark" is not "Dark Matter".
        let is_same = |show: &&Show| plain(&show.name) == name;
        let is_variant = |show: &&Show| show.name.split_once(" (").is_some_and(|(start, _)| plain(start) == name);
        let shows = shows.shows;
        let Some(show) = shows.iter().filter(has_season).find(is_same).or_else(|| shows.iter().filter(has_season).find(is_variant)) else {
            return Ok(vec![]);
        };
        // The same series can be listed several times, each with other files.
        let is_listed_again = |other: &&Show| other.id != show.id && show.tv_db_id.is_some_and(|number| number > 0 && other.tv_db_id == Some(number));
        let listed: Vec<_> = iter::once(show).chain(shows.iter().filter(has_season).filter(is_listed_again).take(LISTED - 1)).map(|show| show.id.as_str()).collect();

        let mut offers = vec![];
        for language in &wanted.languages {
            // Portuguese is two languages there, and one here.
            let codes = match language.as_str() {
                "por" => vec!["pt-br", "pt"],
                other => two_letters(other).into_iter().collect(),
            };
            let questions: Vec<(&str, &str)> = codes.iter().flat_map(|code| listed.iter().map(move |id| (*code, *id))).collect();
            for (code, id) in questions {
                let path = ["subtitles", "get", id, &season.to_string(), &episode.to_string(), code];
                let Some(answer) = self.subvault::<Answer>(&path).await? else { continue };
                for entry in answer.matching_subtitles.into_iter().filter(|entry| entry.completed) {
                    let Ok(address) = self.subvault.join(&entry.download_uri) else { continue };
                    // The answer may not send this computer anywhere else.
                    if address.origin() != self.subvault.origin() {
                        continue;
                    }
                    let release = entry.version.unwrap_or_default();
                    let found = FoundSubtitle {
                        id: format!("sv{}", entry.subtitle_id),
                        language: language.clone(),
                        fit: SubtitleFit::Other,
                        release,
                        is_hearing_impaired: entry.hearing_impaired,
                    };
                    offers.push((Offer { found, get: Get::Address(address) }, false, entry.download_count));
                }
            }
        }
        Ok(best_first(offers, wanted))
    }

    /// None when it does not know the series, or does not have the language.
    async fn subvault<T: DeserializeOwned>(&self, path: &[&str]) -> Result<Option<T>, Trouble> {
        let mut address = self.subvault.clone();
        address.path_segments_mut().expect("an address with a path").extend(path);
        let response = send(self.client.get(address)).await?;
        match response.status() {
            StatusCode::NOT_FOUND | StatusCode::LOCKED => Ok(None),
            status if status.is_success() => json(response).await.map(Some),
            _ => Err(Trouble::NoAnswer),
        }
    }

    async fn ask_open_subtitles(&self, wanted: &Wanted) -> Result<Vec<Offer>, Trouble> {
        #[derive(Deserialize)]
        struct Answer {
            data: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            attributes: Attributes,
        }
        #[derive(Deserialize)]
        struct Attributes {
            language: Option<String>,
            release: Option<String>,
            #[serde(default)]
            download_count: u64,
            #[serde(default)]
            hearing_impaired: bool,
            #[serde(default)]
            foreign_parts_only: bool,
            #[serde(default)]
            ai_translated: bool,
            #[serde(default)]
            moviehash_match: bool,
            #[serde(default)]
            files: Vec<Part>,
        }
        #[derive(Deserialize)]
        struct Part {
            file_id: i64,
        }

        let mut languages: Vec<_> = wanted.languages.iter().flat_map(|language| match language.as_str() {
            "por" => vec!["pt-br", "pt-pt"],
            "zho" => vec!["zh-cn", "zh-tw"],
            other => two_letters(other).into_iter().collect(),
        }).collect();
        languages.sort();
        if languages.is_empty() {
            return Ok(vec![]);
        }
        let mut address = self.open_subtitles("subtitles");
        {
            // In the order of the alphabet and in small letters, as its documentation asks.
            let mut query = address.query_pairs_mut();
            if let Some((_, episode)) = wanted.episode {
                query.append_pair("episode_number", &episode.to_string());
            }
            query.append_pair("languages", &languages.join(","));
            if let Some(hash) = wanted.file.as_deref().and_then(|file| fingerprint(file).ok().flatten()) {
                query.append_pair("moviehash", &hash);
            }
            query.append_pair("query", &wanted.title.to_lowercase());
            match (wanted.episode, wanted.year) {
                (Some((season, _)), _) => query.append_pair("season_number", &season.to_string()).append_pair("type", "episode"),
                (None, Some(year)) => query.append_pair("type", "movie").append_pair("year", &year.to_string()),
                (None, None) => query.append_pair("type", "movie"),
            };
        }
        let answer: Answer = json(self.with_key(self.client.get(address)).await?).await?;
        let offers = answer.data.into_iter().filter_map(|Entry { attributes: entry }| {
            // A film on two discs has two files, and neither fits. Foreign parts alone are not what was asked for.
            let [part] = entry.files.as_slice() else { return None };
            let language = canonical(entry.language.as_deref()?)?;
            if entry.foreign_parts_only || !wanted.languages.contains(&language) {
                return None;
            }
            let found = FoundSubtitle {
                id: format!("os{}", part.file_id),
                language,
                release: entry.release.unwrap_or_default(),
                fit: if entry.moviehash_match { SubtitleFit::File } else { SubtitleFit::Other },
                is_hearing_impaired: entry.hearing_impaired,
            };
            Some((Offer { found, get: Get::Number(part.file_id) }, entry.ai_translated, entry.download_count))
        });
        Ok(best_first(offers.collect(), wanted))
    }

    fn open_subtitles(&self, name: &str) -> Url {
        let mut address = self.open_subtitles.clone();
        address.path_segments_mut().expect("an address with a path").push(name);
        address
    }

    async fn with_key(&self, request: RequestBuilder) -> Result<Response, Trouble> {
        let key = self.key.as_deref().ok_or(Trouble::NoKey)?;
        let response = send(request.header("Api-Key", key).header("Accept", "application/json")).await?;
        match response.status() {
            status if status.is_success() => Ok(response),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Trouble::WrongKey),
            StatusCode::NOT_ACCEPTABLE => Err(Trouble::Limit),
            _ => Err(Trouble::NoAnswer),
        }
    }

    pub async fn take(&self, offer: &Offer) -> Result<Words, Trouble> {
        #[derive(Deserialize)]
        struct Link {
            link: String,
        }
        let address = match &offer.get {
            Get::Address(address) => address.clone(),
            Get::Number(number) => {
                let request = self.client.post(self.open_subtitles("download")).json(&serde_json::json!({ "file_id": number }));
                let answer: Link = json(self.with_key(request).await?).await?;
                Url::parse(&answer.link).map_err(|_| Trouble::NoAnswer)?
            }
        };
        // The key stays out of this one: the address may belong to another computer.
        let response = send(self.client.get(address)).await?;
        if !response.status().is_success() {
            return Err(Trouble::NoAnswer);
        }
        let bytes = body(response).await?;
        read_words(&bytes, &offer.found.language).ok_or(Trouble::Unusable)
    }
}

async fn send(request: RequestBuilder) -> Result<Response, Trouble> {
    // The error could hold the address, so it goes no further.
    request.send().await.map_err(|_| Trouble::NoAnswer)
}

async fn json<T: DeserializeOwned>(response: Response) -> Result<T, Trouble> {
    serde_json::from_slice(&body(response).await?).map_err(|_| Trouble::NoAnswer)
}

/// Stops at the limit, whatever length was announced.
async fn body(mut response: Response) -> Result<Vec<u8>, Trouble> {
    let mut bytes = vec![];
    while let Some(piece) = response.chunk().await.map_err(|_| Trouble::NoAnswer)? {
        if bytes.len() + piece.len() > LARGEST {
            return Err(Trouble::Unusable);
        }
        bytes.extend_from_slice(&piece);
    }
    Ok(bytes)
}

/// Sorts what was found, with its translation by machine and its downloads, and leaves out the long tail.
fn best_first(mut offers: Vec<(Offer, bool, u64)>, wanted: &Wanted) -> Vec<Offer> {
    let file = wanted.file.as_deref().and_then(Path::file_stem).unwrap_or_default().to_string_lossy();
    let mine = Release::read(&file);
    for (Offer { found, .. }, ..) in &mut offers {
        if found.fit == SubtitleFit::Other && mine.has_same_maker(&found.release) {
            found.fit = SubtitleFit::Release;
        }
    }
    offers.sort_by_key(|(Offer { found, .. }, is_by_machine, downloads)| {
        let language = wanted.languages.iter().position(|language| *language == found.language);
        let has_other_source = !mine.has_same_source(&found.release);
        let fit = match found.fit {
            SubtitleFit::File => 0,
            SubtitleFit::Release => 1,
            SubtitleFit::Other => 2,
        };
        (language, *is_by_machine, fit, has_other_source, found.is_hearing_impaired, Reverse(*downloads))
    });
    let mut kept: Vec<Offer> = vec![];
    for (offer, ..) in offers {
        let is_double = kept.iter().any(|other| other.found.id == offer.found.id);
        if !is_double && kept.iter().filter(|other| other.found.language == offer.found.language).count() < EACH {
            kept.push(offer);
        }
    }
    kept
}

/// What a file name says about where the picture came from. Subtitles for another source often run early or late.
struct Release {
    /// Who made it: the word after the last hyphen.
    maker: Option<String>,
    source: Option<Source>,
}

#[derive(PartialEq, Clone, Copy)]
enum Source {
    Web,
    Disc,
    Tv,
}

impl Release {
    fn read(name: &str) -> Release {
        let maker = name.rsplit_once('-').map(|(_, last)| last.trim().to_lowercase());
        let is_maker = |word: &String| {
            (3..=15).contains(&word.len()) && word.chars().all(char::is_alphanumeric) && !word.chars().all(|c| c.is_ascii_digit()) && word != "ray" && word != "rip"
        };
        // Only a name that says its source is that of a release. "Spider-Man" was not made by Man.
        let source = source(name);
        Release { maker: maker.filter(|word| source.is_some() && is_maker(word)), source }
    }

    fn has_same_maker(&self, release: &str) -> bool {
        self.maker.as_ref().is_some_and(|maker| words_of(release).any(|word| word == *maker))
    }

    /// True as well when nobody knows.
    fn has_same_source(&self, release: &str) -> bool {
        // One file can be made for several releases, listed with commas.
        let mut theirs = release.split(',').filter_map(source).peekable();
        self.source.is_none() || theirs.peek().is_none() || theirs.any(|source| Some(source) == self.source)
    }
}

fn source(name: &str) -> Option<Source> {
    words_of(name).find_map(|word| match word.as_str() {
        "web" | "webdl" | "webrip" => Some(Source::Web),
        "bluray" | "blu" | "bdrip" | "brrip" | "bdremux" | "remux" | "dvdrip" | "dvd" => Some(Source::Disc),
        "hdtv" => Some(Source::Tv),
        _ => None,
    })
}

fn words_of(name: &str) -> impl Iterator<Item = String> + '_ {
    name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase)
}

fn plain(name: &str) -> String {
    words_of(name).collect()
}

/// The fingerprint OpenSubtitles knows files by: the size, and the first and last 64 KB as numbers, added up.
/// None for a file too small to have one.
fn fingerprint(path: &Path) -> io::Result<Option<String>> {
    const PART: usize = 64 * 1024;
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size < 2 * PART as u64 {
        return Ok(None);
    }
    let mut sum = size;
    let mut part = vec![0; PART];
    for start in [0, size - PART as u64] {
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut part)?;
        sum = part.chunks_exact(8).fold(sum, |sum, eight| sum.wrapping_add(u64::from_le_bytes(eight.try_into().expect("eight bytes"))));
    }
    Ok(Some(format!("{sum:016x}")))
}

/// Text in whatever encoding, as text. None for anything that is not a subtitle file, archives and web pages included.
fn read_words(bytes: &[u8], language: &str) -> Option<Words> {
    let encoding = match Encoding::for_bom(bytes) {
        Some((encoding, _)) => encoding,
        None if std::str::from_utf8(bytes).is_ok() => UTF_8,
        None => {
            let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
            detector.feed(bytes, true);
            detector.guess(home(language).map(str::as_bytes), Utf8Detection::Allow)
        }
    };
    let text = encoding.decode(bytes).0.into_owned();
    if text.contains('\0') {
        return None;
    }
    let start = text.trim_start();
    let ending = if start.starts_with("WEBVTT") {
        "vtt"
    } else if start.starts_with("[Script Info]") && text.contains("Dialogue:") {
        "ass"
    } else if start.starts_with(|c: char| c.is_ascii_digit()) && text.lines().take(20).any(is_time) {
        "srt"
    } else {
        return None;
    };
    Some(Words { text, ending })
}

/// Such as "00:01:02,500 --> 00:01:04,000".
fn is_time(line: &str) -> bool {
    let is_clock = |text: &str| text.split(':').count() == 3 && text.starts_with(|c: char| c.is_ascii_digit());
    line.split_once("-->").is_some_and(|(from, to)| is_clock(from.trim()) && is_clock(to.trim()))
}

/// The country an old encoding most likely comes from, as its ending on the web.
fn home(language: &str) -> Option<&'static str> {
    Some(match language {
        "ara" | "urd" => "eg",
        "bul" => "bg",
        "ces" => "cz",
        "ell" => "gr",
        "fas" => "ir",
        "heb" => "il",
        "hrv" => "hr",
        "hun" => "hu",
        "jpn" => "jp",
        "kor" => "kr",
        "pol" => "pl",
        "ron" => "ro",
        "rus" => "ru",
        "slk" => "sk",
        "slv" => "si",
        "srp" => "rs",
        "tha" => "th",
        "tur" => "tr",
        "ukr" => "ua",
        "vie" => "vn",
        "zho" => "cn",
        _ => return None,
    })
}

/// Keeps a file in the app's folder for this film, under a name that says its language when the film opens again.
pub fn keep(folder: &Path, found: &FoundSubtitle, words: &Words) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    // The id comes from outside, so nothing but letters and numbers of it goes into a name.
    let id: String = found.id.chars().filter(char::is_ascii_alphanumeric).take(64).collect();
    let sounds = if found.is_hearing_impaired { ".sdh" } else { "" };
    let file = folder.join(format!("{KEPT}.{}{sounds}.{id}.{}", found.language, words.ending));
    // Half a file must never look like a whole one.
    let unfinished = file.with_extension("part");
    fs::write(&unfinished, &words.text)?;
    fs::rename(&unfinished, &file)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use scoutvision_core::with_kept;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    const SRT: &str = "1\r\n00:00:01,000 --> 00:00:02,500\r\nHello there.\r\n";

    /// A small service that answers by the start of the request line, and remembers everything it was sent.
    struct Service {
        address: String,
        heard: Arc<Mutex<Vec<String>>>,
    }

    async fn service(answers: Vec<(&'static str, u16, Vec<u8>)>) -> Service {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(vec![]));
        let (notes, here) = (heard.clone(), address.clone());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = vec![];
                let mut piece = [0; 4096];
                loop {
                    let count = stream.read(&mut piece).await.unwrap_or(0);
                    request.extend_from_slice(&piece[..count]);
                    let text = String::from_utf8_lossy(&request).to_lowercase();
                    let Some(head) = text.find("\r\n\r\n") else { continue };
                    let length = text.split("content-length: ").nth(1).and_then(|rest| rest.lines().next()?.parse().ok()).unwrap_or(0);
                    if request.len() >= head + 4 + length || count == 0 {
                        break;
                    }
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let (status, body) = answers.iter().find(|(start, ..)| request.starts_with(start)).map_or((404, vec![]), |(_, status, body)| (*status, body.clone()));
                notes.lock().unwrap().push(request);
                let body = match String::from_utf8(body) {
                    Ok(text) => text.replace("{here}", &here).into_bytes(),
                    Err(bytes) => bytes.into_bytes(),
                };
                let head = format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&[head.as_bytes(), &body].concat()).await;
            }
        });
        Service { address, heard }
    }

    impl Service {
        fn sources(&self, key: Option<&str>) -> Sources {
            Sources::at(&self.address, &format!("{}/api/v1", self.address), key.map(Into::into))
        }

        fn heard(&self) -> Vec<String> {
            self.heard.lock().unwrap().clone()
        }
    }

    fn film(path: &str) -> Film {
        let name = Name::read(Path::new(path));
        Film { id: "a1".into(), path: path.into(), subtitle: name.subtitle(), title: name.title }
    }

    fn wanted(path: &str, languages: &[&str]) -> Wanted {
        Wanted::new(&film(path), &languages.iter().map(|l| l.to_string()).collect::<Vec<_>>(), true)
    }

    fn entry(id: &str, version: &str, hearing: bool, downloads: u64) -> serde_json::Value {
        json!({"subtitleId": id, "version": version, "completed": true, "hearingImpaired": hearing, "downloadUri": format!("/subtitles/download/{id}"), "downloadCount": downloads})
    }

    fn data(value: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&value).unwrap()
    }

    fn ids(offers: &[Offer]) -> Vec<&str> {
        offers.iter().map(|offer| offer.found.id.as_str()).collect()
    }

    #[test]
    fn what_to_look_for() {
        for (path, title, year, episode) in [
            ("/f/Dune.Part.Two.2024.2160p.WEB-DL.mkv", "Dune Part Two", Some(2024), None),
            ("/f/Northbound.S02E05.The.Pass.1080p.WEB.mkv", "Northbound", None, Some((2, 5))),
            ("/f/Northbound.S01E01E02.mkv", "Northbound", None, Some((1, 1))),
            ("/f/2001 A Space Odyssey (1968).mkv", "2001 A Space Odyssey", Some(1968), None),
            ("/f/Holiday.mkv", "Holiday", None, None),
        ] {
            let wanted = wanted(path, &["en", "eng", "ur"]);
            assert_eq!((wanted.title.as_str(), wanted.year, wanted.episode), (title, year, episode), "{path}");
            assert_eq!(wanted.languages, ["eng", "urd"]);
        }
        // On its way from a friend: the path is an address, and says nothing.
        let arriving = Film { path: "http://127.0.0.1:5000/x.mkv".into(), ..film("/f/Northbound.S02E05.mkv") };
        let wanted = Wanted::new(&arriving, &["eng".into()], false);
        assert_eq!((wanted.title.as_str(), wanted.episode, wanted.file), ("Northbound", Some((2, 5)), None));
    }

    #[tokio::test]
    async fn an_episode_needs_no_key() {
        let service = service(vec![
            ("GET /shows/search/The%20Pass ", 200, data(json!({"shows": [
                {"id": "wrong", "name": "The Pass Over", "seasons": [1]}, {"id": "old", "name": "The Pass", "seasons": []}, {"id": "right", "name": "The Pass (US)", "seasons": [1]}]}))),
            ("GET /subtitles/get/right/1/2/en ", 200, data(json!({"matchingSubtitles": [
                entry("tv", "HDTV-LOL", false, 900), entry("deaf", "WEB-DL.TEPES", true, 5), entry("web", "WEBRip-ION10, WEB.720p-GGEZ", false, 50),
                entry("mine", "ATVP.WEB-DL.1080p-TEPES", false, 1),
                {"subtitleId": "half", "version": "", "completed": false, "hearingImpaired": false, "downloadUri": "/x"},
                {"subtitleId": "away", "version": "", "completed": true, "hearingImpaired": false, "downloadUri": "https://elsewhere.example/x"}]}))),
            ("GET /subtitles/get/right/1/2/ur ", 423, vec![]),
            ("GET /subtitles/download/mine ", 200, SRT.into()),
        ]).await;
        let sources = service.sources(None);
        let (source, offers) = sources.find(&wanted("/secret folder/The.Pass.S01E02.1080p.WEB-DL-TEPES.mkv", &["eng", "urd"])).await.unwrap();
        assert_eq!(source, SubtitleSource::Subvault);
        assert_eq!(ids(&offers), ["svmine", "svdeaf", "svweb", "svtv"]);
        assert_eq!(offers[0].found.fit, SubtitleFit::Release);
        assert_eq!(offers[2].found.fit, SubtitleFit::Other);
        assert_eq!(sources.take(&offers[0]).await.unwrap(), Words { text: SRT.into(), ending: "srt" });

        // Exactly these questions, and nothing in them but the names and numbers.
        let heard = service.heard();
        assert_eq!(heard.iter().map(|request| request.lines().next().unwrap()).collect::<Vec<_>>(), [
            "GET /shows/search/The%20Pass HTTP/1.1", "GET /subtitles/get/right/1/2/en HTTP/1.1", "GET /subtitles/get/right/1/2/ur HTTP/1.1", "GET /subtitles/download/mine HTTP/1.1",
        ]);
        for request in heard {
            let mut names: Vec<_> = request.trim().lines().skip(1).map(|line| line.split(':').next().unwrap().to_lowercase()).collect();
            names.sort();
            assert_eq!(names, ["accept", "host", "user-agent"]);
            assert!(request.contains(AGENT) && !request.contains("secret"));
        }
    }

    #[tokio::test]
    async fn a_series_listed_twice_is_asked_for_twice() {
        let service = service(vec![
            ("GET /shows/search/The%20Pass ", 200, data(json!({"shows": [
                {"id": "empty", "name": "The Pass?", "seasons": [1], "tvDbId": 7}, {"id": "full", "name": "The Pass...?", "seasons": [1], "tvDbId": 7},
                {"id": "other", "name": "The Pass Over", "seasons": [1], "tvDbId": 8}]}))),
            ("GET /subtitles/get/empty/1/2/en ", 200, data(json!({"matchingSubtitles": []}))),
            ("GET /subtitles/get/full/1/2/en ", 200, data(json!({"matchingSubtitles": [entry("here", "WEB-DL", false, 1)]}))),
        ]).await;
        let (_, offers) = service.sources(None).find(&wanted("/f/The.Pass.S01E02.mkv", &["eng"])).await.unwrap();
        assert_eq!(ids(&offers), ["svhere"]);
        assert_eq!(service.heard().len(), 3);
    }

    #[tokio::test]
    async fn a_film_without_a_key_sends_nothing() {
        let service = service(vec![]).await;
        assert_eq!(service.sources(None).find(&wanted("/f/Salt.Country.2021.mkv", &["eng"])).await.unwrap_err(), Trouble::NoKey);
        assert!(service.heard().is_empty());
    }

    fn open_entry(number: i64, language: &str, release: &str, more: serde_json::Value) -> serde_json::Value {
        let mut attributes = json!({"language": language, "release": release, "download_count": 10, "hearing_impaired": false, "files": [{"file_id": number, "file_name": "x"}]});
        attributes.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({"id": "1", "type": "subtitle", "attributes": attributes})
    }

    #[tokio::test]
    async fn a_film_with_a_key() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Salt.Country.2021.2160p.BluRay-NORTH.mkv");
        fs::write(&path, vec![0; 200_000]).unwrap();
        let service = service(vec![
            ("GET /api/v1/subtitles?", 200, data(json!({"data": [
                open_entry(1, "ur", "WEB-DL", json!({})),
                open_entry(2, "en", "WEB-DL-SOUTH", json!({"download_count": 5000})),
                open_entry(3, "en", "BluRay", json!({"download_count": 90, "ai_translated": true})),
                open_entry(4, "en", "2160p.BluRay-NORTH", json!({})),
                open_entry(5, "en", "", json!({"moviehash_match": true})),
                open_entry(6, "en", "", json!({"foreign_parts_only": true})),
                open_entry(7, "fr", "", json!({})),
                open_entry(8, "en", "", json!({"files": [{"file_id": 8}, {"file_id": 9}]})),
            ]}))),
            ("POST /api/v1/download ", 200, br#"{"link": "{here}/file/5", "file_name": "x.srt", "requests": 1, "remaining": 4}"#.to_vec()),
            ("GET /file/5 ", 200, SRT.into()),
        ]).await;
        let sources = service.sources(Some("k3y"));
        let (source, offers) = sources.find(&wanted(&path.to_string_lossy(), &["eng", "urd"])).await.unwrap();
        assert_eq!(source, SubtitleSource::OpenSubtitles);
        assert_eq!(ids(&offers), ["os5", "os4", "os2", "os3", "os1"]);
        assert_eq!(offers[0].found.fit, SubtitleFit::File);
        assert_eq!(sources.take(&offers[0]).await.unwrap().text, SRT);

        let heard = service.heard();
        // 200000 bytes of nothing: the size is the whole sum.
        assert!(heard[0].starts_with("GET /api/v1/subtitles?languages=en%2Cur&moviehash=0000000000030d40&query=salt+country&type=movie&year=2021 HTTP/1.1"), "{}", heard[0]);
        assert!(heard[0].to_lowercase().contains("api-key: k3y") && heard[1].ends_with(r#"{"file_id":5}"#));
        assert!(!heard[2].contains("k3y") && !heard.concat().contains("NORTH"));
    }

    #[tokio::test]
    async fn what_can_go_wrong() {
        let salt = || wanted("/f/Salt.Country.2021.mkv", &["eng"]);
        for (status, body, trouble) in [
            (401, "", Trouble::WrongKey), (403, r#"{"message": "You cannot consume this service"}"#, Trouble::WrongKey),
            (406, "", Trouble::Limit), (500, "", Trouble::NoAnswer), (200, "<html>", Trouble::NoAnswer),
        ] {
            let service = service(vec![("GET", status, body.into())]).await;
            assert_eq!(service.sources(Some("k")).find(&salt()).await.unwrap_err(), trouble, "{status}");
        }
        let nobody = Sources::at("http://127.0.0.1:1", "http://127.0.0.1:1", Some("k".into()));
        assert_eq!(nobody.find(&salt()).await.unwrap_err(), Trouble::NoAnswer);

        let mut huge = SRT.as_bytes().to_vec();
        huge.resize(LARGEST + 1, b'a');
        let service = service(vec![("GET /huge ", 200, huge), ("GET /page ", 200, b"<html>1</html>".to_vec()), ("GET /gone ", 404, vec![])]).await;
        let found = FoundSubtitle { id: "sv1".into(), language: "eng".into(), release: String::new(), fit: SubtitleFit::Other, is_hearing_impaired: false };
        for (path, trouble) in [("huge", Trouble::Unusable), ("page", Trouble::Unusable), ("gone", Trouble::NoAnswer)] {
            let offer = Offer { found: found.clone(), get: Get::Address(Url::parse(&format!("{}/{path}", service.address)).unwrap()) };
            assert_eq!(service.sources(None).take(&offer).await.unwrap_err(), trouble, "{path}");
        }
    }

    #[test]
    fn old_encodings_become_plain_text() {
        let srt = |line: &str| format!("1\n00:00:01,000 --> 00:00:02,500\n{line}\n\n2\n00:00:03,000 --> 00:00:04,500\n{line}\n");
        for (language, name, line) in [
            ("rus", "windows-1251", "Мы шли, пока дорога не кончилась."), ("fra", "windows-1252", "Où est passée la forêt, mon frère ?"),
            ("ell", "windows-1253", "Περπατήσαμε μέχρι το τέλος του δρόμου."), ("ara", "windows-1256", "مشينا حتى انتهى الطريق بنا هنا"),
            ("zho", "gbk", "我们一直走到路的尽头，然后停了下来。"), ("urd", "utf-8", "ہم چلتے رہے یہاں تک کہ راستہ ختم ہو گیا۔"),
        ] {
            let bytes = Encoding::for_label(name.as_bytes()).unwrap().encode(&srt(line)).0.into_owned();
            assert_eq!(read_words(&bytes, language), Some(Words { text: srt(line), ending: "srt" }), "{name}");
        }
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(srt("Hallo").encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(read_words(&wide, "deu").unwrap().text, srt("Hallo"));
        assert_eq!(read_words("\u{feff}WEBVTT\n\n00:01.000 --> 00:02.000\nHi".as_bytes(), "eng").unwrap().ending, "vtt");
        assert_eq!(read_words(b"[Script Info]\n[Events]\nDialogue: 0,0:00:01.00", "eng").unwrap().ending, "ass");
    }

    #[test]
    fn anything_else_is_refused() {
        for bytes in [&b""[..], b"PK\x03\x04 00:00:01,000 --> 00:00:02,000", b"\x1f\x8b\x08", b"<!doctype html><p>1</p>", b"1\nNo times at all", b"MZ\0\0", b"1\n00:00:01,000 --> 00:00:02,000\n\0"] {
            assert_eq!(read_words(bytes, "eng"), None, "{bytes:?}");
        }
    }

    #[test]
    fn a_kept_file_is_there_next_time() {
        let folder = tempfile::tempdir().unwrap();
        let kept = folder.path().join("a1");
        let found = |id: &str, language: &str, is_hearing_impaired| FoundSubtitle { id: id.into(), language: language.into(), release: String::new(), fit: SubtitleFit::Other, is_hearing_impaired };
        let words = Words { text: SRT.into(), ending: "srt" };
        let file = keep(&kept, &found("sv../../x", "eng", true), &words).unwrap();
        assert_eq!(file, kept.join("online.eng.sdh.svx.srt"));
        keep(&kept, &found("os7", "urd", false), &words).unwrap();
        let all = with_kept(vec![], &kept);
        assert_eq!(all.iter().map(|s| (s.language.as_deref(), s.is_hearing_impaired)).collect::<Vec<_>>(), [(Some("eng"), true), (Some("urd"), false)]);
        assert_eq!(fs::read_to_string(&all[1].path).unwrap(), SRT);
        assert_eq!(fs::read_dir(&kept).unwrap().count(), 2);
    }

    #[test]
    fn the_fingerprint_of_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("film.mkv");
        let mut bytes = vec![0; 131_072];
        bytes[0] = 1;
        bytes[131_071] = 0x80;
        fs::write(&path, &bytes).unwrap();
        assert_eq!(fingerprint(&path).unwrap().unwrap(), "8000000000020001");
        fs::write(&path, &bytes[1..]).unwrap();
        assert_eq!(fingerprint(&path).unwrap(), None);
    }

    /// Asks the real service about a well-known series. Run by hand: cargo test -- --ignored
    #[tokio::test]
    #[ignore]
    async fn the_real_service_answers() {
        let sources = Sources::new(None);
        let (_, offers) = sources.find(&wanted("/f/Severance.S01E02.1080p.WEB-DL-TEPES.mkv", &["eng", "fra"])).await.unwrap();
        assert_eq!(offers[0].found.fit, SubtitleFit::Release);
        assert_eq!(sources.take(&offers[0]).await.unwrap().ending, "srt");
    }
}
