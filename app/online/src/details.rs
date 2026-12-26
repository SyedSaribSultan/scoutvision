//! Film details. Films come from Wikipedia and Wikidata, series from TVmaze. None of them needs a
//! key. With a key of the viewer's own, TMDB answers for both.
//!
//! Only the title, the year and the words typed into the search go out. Season, episode and length are compared
//! here. An answer is taken only when title, year and length fit one film and no other. Every answer
//! is kept on the disk, so nothing is asked twice.

mod fit;
mod tmdb;
mod tvmaze;
mod wikipedia;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::StatusCode;
use scoutvision_core::Name;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Says what it does, and nothing about whose computer it is.
const CLIENT: &str = "film-details/1.0";
const PATIENCE: Duration = Duration::from_secs(20);
/// After an answer like "too many questions" nothing is asked for this long.
const REST: Duration = Duration::from_secs(120);
/// How long a busy search needs, and how long somebody who looks at the page would wait for a turn.
const MOMENT: Duration = Duration::from_secs(4);
const WORTH_A_WAIT: Duration = Duration::from_secs(20);
const TRIES: usize = 3;
const DAY: u64 = 24 * 60 * 60;
/// A film nobody knew may be known a month later.
const ASK_AGAIN: u64 = 30 * DAY;
/// TMDB allows its answers to be kept for six months.
const TMDB_KEEPS: u64 = 180 * DAY;
/// A running series gets new episodes.
const NEW_EPISODES: u64 = 7 * DAY;

/// The film somebody wants to know more about, as far as its file tells.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    /// First and last episode in the file. A film has none.
    pub episodes: Option<(u32, u32)>,
    /// 0 when unknown.
    pub seconds: f64,
}

impl Asked {
    pub fn of(path: &Path, seconds: f64) -> Asked {
        let Name { title, year, season, episodes, .. } = Name::read(path);
        Asked { title, year, season, episodes, seconds }
    }

    /// A year or an episode number is how films and series are named. A video without them may be a private
    /// one, so its name only goes out when the viewer asks.
    pub fn is_named_like_a_film(&self) -> bool {
        self.year.is_some() || self.episodes.is_some()
    }

    /// The name of the file its answer is kept in. All episodes of a series share one.
    fn key(&self) -> String {
        let kind = if self.episodes.is_some() { "series" } else { "film" };
        let title: String = fit::plain(&self.title).chars().take(60).collect();
        self.year.map_or_else(|| format!("{kind}-{title}"), |year| format!("{kind}-{title}-{year}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Wikipedia,
    TVmaze,
    #[serde(rename = "TMDB")]
    Tmdb,
}

/// What a source knows about a film or a whole series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    /// The source's own number for it, behind the source: "tvmaze-1".
    id: String,
    source: Source,
    /// The page to read more on. The licences ask for this link.
    link: String,
    title: String,
    /// Other names it goes by.
    names: Vec<String>,
    year: Option<u32>,
    minutes: Option<f64>,
    genres: Vec<String>,
    story: Option<String>,
    directors: Vec<String>,
    cast: Vec<String>,
    episodes: Vec<Episode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Episode {
    season: u32,
    number: u32,
    title: String,
    story: Option<String>,
    minutes: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Answer {
    Found(Box<Entry>),
    /// Films of that name exist, but none of them is certain.
    Unsure,
    Nothing,
    /// The viewer wants no details for it.
    Removed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    /// Seconds since 1970.
    at: u64,
    /// Chosen by hand, so nothing is checked or asked again.
    by_viewer: bool,
    answer: Answer,
}

/// What the interface shows. The mirror is FilmDetails in contract.ts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Details {
    Found {
        source: Source,
        link: String,
        title: String,
        year: Option<u32>,
        genres: Vec<String>,
        story: Option<String>,
        directors: Vec<String>,
        cast: Vec<String>,
        episode: Option<String>,
    },
    Unsure,
    Nothing,
    Removed,
    /// Nobody has asked yet.
    Unknown,
    /// The switch is off.
    Off,
    /// The source could not be reached, or wants to be left alone for a while.
    Offline,
}

/// One film to choose from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    /// Such as "2024 film by Denis Villeneuve".
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// No connection, no answer, or an answer nobody can read.
    Unreachable(String),
    /// Too many questions. Ask again after a while.
    Busy,
    BadKey,
    Disk(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Trouble::Unreachable(why) => write!(f, "no answer: {why}"),
            Trouble::Busy => f.write_str("too many questions for now"),
            Trouble::BadKey => f.write_str("the key was not accepted"),
            Trouble::Disk(why) => write!(f, "the answer was not kept: {why}"),
        }
    }
}
impl std::error::Error for Trouble {}

impl From<std::io::Error> for Trouble {
    fn from(error: std::io::Error) -> Self {
        Trouble::Disk(error.to_string())
    }
}
impl From<reqwest::Error> for Trouble {
    fn from(error: reqwest::Error) -> Self {
        // The address may hold a key.
        Trouble::Unreachable(error.without_url().to_string())
    }
}

/// Where the sources live. Tests point them at this computer.
struct Places {
    wikipedia: String,
    wikidata: String,
    tvmaze: String,
    tmdb: String,
}

pub struct Book {
    answers: PathBuf,
    client: reqwest::Client,
    places: Places,
    /// What was read from the disk already.
    read: Mutex<HashMap<String, Option<Kept>>>,
    asked: Mutex<HashMap<Source, VecDeque<Instant>>>,
    rests_until: Mutex<HashMap<Source, Instant>>,
}

/// How a question is asked: with whose key, and how urgently.
struct Trip<'a> {
    book: &'a Book,
    key: Option<&'a str>,
    /// Nobody waits for it, so it leaves room for a question somebody does wait for.
    is_quiet: bool,
}

impl Book {
    /// Nothing is made on the disk before there is something to keep.
    pub fn new(answers: PathBuf) -> Book {
        Book::with(answers, Places {
            wikipedia: "https://en.wikipedia.org/w/api.php".into(),
            wikidata: "https://www.wikidata.org/w/api.php".into(),
            tvmaze: "https://api.tvmaze.com".into(),
            tmdb: "https://api.themoviedb.org/3".into(),
        })
    }

    fn with(answers: PathBuf, places: Places) -> Book {
        let client = reqwest::Client::builder().user_agent(CLIENT).timeout(PATIENCE).build().expect("a client without special wishes");
        Book { answers, client, places, read: Mutex::default(), asked: Mutex::default(), rests_until: Mutex::default() }
    }

    /// What is known without asking anybody.
    pub fn known(&self, asked: &Asked) -> Details {
        let Some(Kept { by_viewer, answer, .. }) = self.kept(asked) else { return Details::Unknown };
        match answer {
            Answer::Found(entry) if by_viewer || fit::length(asked, &entry) != Some(false) => self.shown(asked, *entry),
            // Another film of the same name.
            Answer::Found(_) | Answer::Unsure => Details::Unsure,
            Answer::Nothing => Details::Nothing,
            Answer::Removed => Details::Removed,
        }
    }

    /// Looks a film up, unless that was done before. `is_quiet` is for work nobody waits for.
    pub async fn look(&self, asked: &Asked, key: Option<&str>, is_quiet: bool) -> Result<Details, Trouble> {
        let trip = Trip { book: self, key, is_quiet };
        if let Some(kept) = self.kept(asked) {
            if let Answer::Found(entry) = &kept.answer {
                let is_new = asked.episodes.is_some() && entry.episode(asked).is_none();
                // From TMDB only the seasons somebody asked for are there.
                let is_unread = entry.source == Source::Tmdb && key.is_some() && !entry.episodes.iter().any(|episode| Some(episode.season) == asked.season);
                if is_new && (is_unread || now().saturating_sub(kept.at) > NEW_EPISODES) {
                    // Without an answer the old one is still right.
                    if let Ok(mut fresh) = trip.read(&entry.id, asked).await {
                        let is_there = |old: &Episode| fresh.episodes.iter().any(|new| (new.season, new.number) == (old.season, old.number));
                        let others: Vec<_> = entry.episodes.iter().filter(|old| !is_there(old)).cloned().collect();
                        fresh.episodes.extend(others);
                        let entry = fresh;
                        self.keep(asked, Answer::Found(Box::new(entry)), kept.by_viewer)?;
                    }
                }
            }
            return Ok(self.known(asked));
        }
        let answer = match trip.find(asked).await {
            // A key that no longer works must not leave the viewer with nothing.
            Err(Trouble::BadKey) => Trip { key: None, ..trip }.find(asked).await,
            answer => answer,
        }?;
        self.keep(asked, answer, false)?;
        Ok(self.known(asked))
    }

    /// The films or series to choose from, for words the viewer typed.
    pub async fn search(&self, words: &str, is_series: bool, key: Option<&str>) -> Result<Vec<Candidate>, Trouble> {
        let words = words.trim();
        if words.is_empty() {
            return Ok(vec![]);
        }
        let trip = Trip { book: self, key, is_quiet: false };
        match trip.search(words, is_series).await {
            Err(Trouble::BadKey) => Trip { key: None, ..trip }.search(words, is_series).await,
            found => found,
        }
    }

    /// Takes the viewer's word for it.
    pub async fn choose(&self, asked: &Asked, id: &str, key: Option<&str>) -> Result<Details, Trouble> {
        let entry = Trip { book: self, key, is_quiet: false }.read(id, asked).await?;
        self.keep(asked, Answer::Found(Box::new(entry)), true)?;
        Ok(self.known(asked))
    }

    /// Takes the details away and keeps them away.
    pub fn remove(&self, asked: &Asked) -> Result<(), Trouble> {
        self.keep(asked, Answer::Removed, true)
    }

    pub async fn takes_key(&self, key: &str) -> Result<bool, Trouble> {
        match tmdb::check(&Trip { book: self, key: Some(key), is_quiet: false }).await {
            Ok(()) => Ok(true),
            Err(Trouble::BadKey) => Ok(false),
            Err(trouble) => Err(trouble),
        }
    }

    fn shown(&self, asked: &Asked, entry: Entry) -> Details {
        let episode = entry.episode(asked).cloned();
        Details::Found {
            source: entry.source,
            link: entry.link,
            title: entry.title,
            year: entry.year,
            genres: entry.genres,
            story: episode.as_ref().and_then(|episode| episode.story.clone()).or(entry.story),
            directors: entry.directors,
            cast: entry.cast,
            episode: episode.map(|episode| episode.title),
        }
    }

    /// An answer that is not too old.
    fn kept(&self, asked: &Asked) -> Option<Kept> {
        let key = asked.key();
        let mut read = self.read.lock().unwrap();
        let kept = read.entry(key).or_insert_with_key(|key| {
            let text = std::fs::read(self.answers.join(format!("{key}.json"))).ok()?;
            // A file nobody can read is like none. The next answer replaces it.
            serde_json::from_slice(&text).ok()
        });
        let age = |kept: &Kept| now().saturating_sub(kept.at);
        kept.clone().filter(|kept| match &kept.answer {
            Answer::Found(entry) => entry.source != Source::Tmdb || age(kept) < TMDB_KEEPS,
            Answer::Unsure | Answer::Nothing => age(kept) < ASK_AGAIN,
            Answer::Removed => true,
        })
    }

    fn keep(&self, asked: &Asked, answer: Answer, by_viewer: bool) -> Result<(), Trouble> {
        let key = asked.key();
        let kept = Kept { at: now(), by_viewer, answer };
        std::fs::create_dir_all(&self.answers)?;
        // Written beside and moved over, so that a crash leaves the old answer or the new one.
        let half = self.answers.join(format!("{key}.half"));
        std::fs::write(&half, serde_json::to_vec(&kept).map_err(|e| Trouble::Disk(e.to_string()))?)?;
        std::fs::rename(&half, self.answers.join(format!("{key}.json")))?;
        self.read.lock().unwrap().insert(key, Some(kept));
        Ok(())
    }
}

impl Entry {
    fn episode(&self, asked: &Asked) -> Option<&Episode> {
        let (first, _) = asked.episodes?;
        // Without a season the numbers run through the whole series, as with anime.
        match asked.season {
            Some(season) => self.episodes.iter().find(|episode| episode.season == season && episode.number == first),
            None => self.episodes.iter().filter(|episode| episode.season > 0).nth(first.checked_sub(1)? as usize),
        }
    }
}

impl Trip<'_> {
    async fn find(&self, asked: &Asked) -> Result<Answer, Trouble> {
        let is_series = asked.episodes.is_some();
        let entries = match (self.key, is_series) {
            (Some(_), _) => tmdb::entries(self, asked).await?,
            (None, true) => tvmaze::entries(self, asked).await?,
            (None, false) => wikipedia::entries(self, asked).await?,
        };
        Ok(match fit::choose(asked, entries) {
            fit::Choice::One(entry) => Answer::Found(Box::new(self.complete(*entry).await?)),
            fit::Choice::Several => Answer::Unsure,
            fit::Choice::None => Answer::Nothing,
        })
    }

    async fn search(&self, words: &str, is_series: bool) -> Result<Vec<Candidate>, Trouble> {
        match (self.key, is_series) {
            (Some(_), _) => tmdb::search(self, words, is_series).await,
            (None, true) => tvmaze::search(self, words).await,
            (None, false) => wikipedia::search(self, words).await,
        }
    }

    /// Everything about the one with this id.
    async fn read(&self, id: &str, asked: &Asked) -> Result<Entry, Trouble> {
        let unknown = || Trouble::Unreachable(format!("{id} is not a film of any source"));
        let (source, number) = id.rsplit_once('-').ok_or_else(unknown)?;
        let number: u64 = number.parse().map_err(|_| unknown())?;
        let entry = match source {
            "wikipedia" => wikipedia::entry(self, number).await?,
            "tvmaze" => tvmaze::entry(self, number).await?,
            "tmdb-film" => tmdb::film(self, number).await?,
            "tmdb-series" => tmdb::series(self, number, asked).await?,
            _ => return Err(unknown()),
        };
        self.complete(entry).await
    }

    /// Adds what would have been a waste to ask for every candidate.
    async fn complete(&self, mut entry: Entry) -> Result<Entry, Trouble> {
        if entry.source == Source::Wikipedia {
            wikipedia::name_people(self, &mut entry).await?;
        }
        Ok(entry)
    }

    async fn get(&self, source: Source, address: &str, query: &[(&str, &str)]) -> Result<Value, Trouble> {
        let mut tries = 0;
        loop {
            self.wait_for_turn(source).await?;
            let mut request = self.book.client.get(address).query(query);
            if let (Source::Tmdb, Some(key)) = (source, self.key) {
                // TMDB hands out two kinds of key. The long one goes into the head.
                request = if key.len() > 40 { request.bearer_auth(key) } else { request.query(&[("api_key", key)]) };
            }
            let answer = request.send().await?;
            let wait = match answer.status() {
                StatusCode::UNAUTHORIZED if source == Source::Tmdb => return Err(Trouble::BadKey),
                StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
                    let asked_for = answer.headers().get("retry-after").and_then(|value| value.to_str().ok()?.parse().ok());
                    asked_for.map_or(REST, Duration::from_secs)
                }
                _ => {
                    let answer: Value = answer.error_for_status()?.json().await?;
                    // Wikimedia reports trouble inside a good answer. Its search is often busy for a moment.
                    match answer["error"]["code"].as_str() {
                        None => return Ok(answer),
                        Some(code) if code.contains("too-busy") => MOMENT,
                        Some(code) if code.contains("maxlag") || code.contains("ratelimit") => REST,
                        Some(code) => return Err(Trouble::Unreachable(code.to_owned())),
                    }
                }
            };
            tries += 1;
            if wait > if self.is_quiet { MOMENT } else { WORTH_A_WAIT } || tries == TRIES {
                return Err(self.rest(source, wait.max(MOMENT)));
            }
            tokio::time::sleep(wait).await;
        }
    }

    fn rest(&self, source: Source, wait: Duration) -> Trouble {
        self.book.rests_until.lock().unwrap().insert(source, Instant::now() + wait.min(Duration::from_secs(3600)));
        Trouble::Busy
    }

    /// Keeps to what each source allows somebody without an account.
    async fn wait_for_turn(&self, source: Source) -> Result<(), Trouble> {
        let (most, time) = match source {
            // 10 a minute for a client that does not say who runs it. This one does not.
            Source::Wikipedia => (8, Duration::from_secs(61)),
            // At least 20 in 10 seconds.
            Source::TVmaze => (18, Duration::from_secs(10)),
            Source::Tmdb => (30, Duration::from_secs(10)),
        };
        let most = if self.is_quiet { most / 2 } else { most };
        loop {
            if self.book.rests_until.lock().unwrap().get(&source).is_some_and(|until| *until > Instant::now()) {
                return Err(Trouble::Busy);
            }
            let wait = {
                let mut asked = self.book.asked.lock().unwrap();
                let times = asked.entry(source).or_default();
                while times.front().is_some_and(|at| at.elapsed() >= time) {
                    times.pop_front();
                }
                if times.len() < most {
                    times.push_back(Instant::now());
                    return Ok(());
                }
                // Until so many have run out that there is room again.
                time.saturating_sub(times[times.len() - most].elapsed())
            };
            tokio::time::sleep(wait).await;
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}
fn texts(values: &Value, name: &str, most: usize) -> Vec<String> {
    values.as_array().into_iter().flatten().filter_map(|value| text(if name.is_empty() { value } else { &value[name] })).take(most).collect()
}
/// The year in front of "2024-02-27".
fn year(value: &Value) -> Option<u32> {
    value.as_str()?.get(..4)?.parse().ok()
}
fn number(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}
fn minutes(value: &Value) -> Option<f64> {
    value.as_f64().filter(|minutes| *minutes > 0.0)
}

#[cfg(test)]
mod tests;
