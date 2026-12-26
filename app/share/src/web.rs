//! A film from an address on the web. Several connections fetch different parts of it, and what the player needs
//! next comes first. The pieces land in the same kind of file as those from friends.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail};
use percent_encoding::percent_decode_str;
use reqwest::header::{HeaderMap, ACCEPT_ENCODING, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE};
use reqwest::{Client, Response, StatusCode, Url};
use scoutvision_core::{id_of, samples, VIDEO};
use tokio::task::{spawn_blocking, JoinSet};
use tokio::time::{sleep, timeout};

use crate::film::{clean_name, Pieces};
use crate::links::Trouble;
use crate::swarm::Swarm;

pub const PIECE: u64 = 1 << 20;
const CONNECTIONS: usize = 4;
/// Pieces asked for in one go: few while somebody watches, so that a jump is quick, and many otherwise.
const WATCHED: usize = 8;
const UNWATCHED: usize = 64;
/// A connection that says nothing for this long is dead.
const SILENT: Duration = Duration::from_secs(20);
/// So many refusals in a row, and the link has ended.
const REFUSALS: u32 = 4;
/// A torrent file larger than this is not one.
const LARGEST_TORRENT: usize = 16 << 20;

pub fn client() -> reqwest::Result<Client> {
    // Some sites turn away visitors that say nothing about themselves.
    Client::builder().connect_timeout(Duration::from_secs(15)).read_timeout(SILENT).user_agent("Mozilla/5.0").build()
}

/// What an address leads to.
pub enum Target {
    Film(Found),
    Torrent(Vec<u8>),
}

pub struct Found {
    pub id: String,
    pub file: String,
    pub size: u64,
    pub host: String,
}

/// Asks the address what it has, without fetching it.
pub async fn look(client: &Client, link: &str) -> Result<Target, Trouble> {
    let address = Url::parse(link).ok().filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host()).ok_or(Trouble::NotALink)?;
    let host = address.host_str().unwrap_or("").trim_start_matches("www.").to_owned();
    let answer = client.get(address.clone()).header(RANGE, "bytes=0-0").header(ACCEPT_ENCODING, "identity").send().await.map_err(|_| Trouble::NoAnswer)?;
    if answer.status().is_client_error() && answer.status() != StatusCode::RANGE_NOT_SATISFIABLE {
        return Err(if is_refusal(answer.status()) { Trouble::Ended } else { Trouble::NoAnswer });
    }
    if !answer.status().is_success() {
        return Err(Trouble::NoAnswer);
    }
    let kind = header(answer.headers(), CONTENT_TYPE.as_str()).to_ascii_lowercase();
    let kind = kind.split(';').next().unwrap_or("").trim();
    if matches!(kind, "text/html" | "application/xhtml+xml") {
        return Err(Trouble::WebPage);
    }
    let name = file_name(answer.headers(), answer.url()).or_else(|| file_name(&HeaderMap::new(), &address)).unwrap_or_default();
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()).unwrap_or_default();
    if kind == "application/x-bittorrent" || ending == "torrent" {
        return torrent_file(client, address).await.map(Target::Torrent);
    }
    let file = if VIDEO.contains(&ending.as_str()) {
        name
    } else {
        // Some addresses have no name worth keeping, but the site says what kind of film it is.
        let ending = match kind {
            "video/mp4" => "mp4",
            "video/x-matroska" => "mkv",
            "video/webm" => "webm",
            "video/quicktime" => "mov",
            _ => return Err(Trouble::NoVideo),
        };
        format!("{}.{ending}", if name.is_empty() { "Film" } else { &name })
    };
    let (size, has_ranges) = match total(answer.headers()) {
        Some(size) if answer.status() == StatusCode::PARTIAL_CONTENT => (size, true),
        _ => (header(answer.headers(), CONTENT_LENGTH.as_str()).parse().unwrap_or(0), false),
    };
    if size == 0 {
        return Err(Trouble::NoVideo);
    }
    let id = if has_ranges { content(client, &address, size).await? } else { id_of(size, &[link.as_bytes().to_vec()]) };
    Ok(Target::Film(Found { id, file, size, host }))
}

/// The same id the film has once it lies in the library.
async fn content(client: &Client, address: &Url, size: u64) -> Result<String, Trouble> {
    let ask = |(start, length): (u64, u64)| async move {
        if length == 0 {
            return Ok(vec![]);
        }
        let answer = client.get(address.clone()).header(RANGE, format!("bytes={start}-{}", start + length - 1)).header(ACCEPT_ENCODING, "identity").send().await.map_err(|_| Trouble::NoAnswer)?;
        if answer.status() != StatusCode::PARTIAL_CONTENT {
            return Err(Trouble::NoAnswer);
        }
        let bytes = answer.bytes().await.map_err(|_| Trouble::NoAnswer)?;
        if bytes.len() as u64 == length { Ok(bytes.to_vec()) } else { Err(Trouble::NoAnswer) }
    };
    let [start, middle, end] = samples(size);
    let (start, middle, end) = tokio::try_join!(ask(start), ask(middle), ask(end))?;
    let first = String::from_utf8_lossy(&start[..start.len().min(64)]).trim_start().to_ascii_lowercase();
    if first.starts_with("<!doctype html") || first.starts_with("<html") {
        return Err(Trouble::WebPage);
    }
    Ok(id_of(size, &[start, middle, end]))
}

async fn torrent_file(client: &Client, address: Url) -> Result<Vec<u8>, Trouble> {
    let mut answer = client.get(address).send().await.map_err(|_| Trouble::NoAnswer)?;
    let mut bytes = vec![];
    while let Some(chunk) = answer.chunk().await.map_err(|_| Trouble::NoAnswer)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > LARGEST_TORRENT {
            return Err(Trouble::NoVideo);
        }
    }
    Ok(bytes)
}

fn is_refusal(status: StatusCode) -> bool {
    matches!(status.as_u16(), 401 | 403 | 404 | 410)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or("")
}

/// The whole size, from an answer that is only a part.
fn total(headers: &HeaderMap) -> Option<u64> {
    header(headers, CONTENT_RANGE.as_str()).rsplit_once('/')?.1.parse().ok()
}

/// What the site calls the file, or else the end of its address.
fn file_name(headers: &HeaderMap, address: &Url) -> Option<String> {
    let said = headers.get(CONTENT_DISPOSITION).map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned()).unwrap_or_default();
    let part = |start: &str| {
        let at = said.to_ascii_lowercase().find(start)? + start.len();
        let rest = &said[at..];
        Some(match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next().unwrap_or("").to_owned(),
            None => rest.split(';').next().unwrap_or("").trim().to_owned(),
        })
    };
    let decode = |text: &str| percent_decode_str(text).decode_utf8_lossy().into_owned();
    let named = part("filename*=").and_then(|name| name.split("''").nth(1).map(decode)).or_else(|| part("filename="));
    let last = || address.path_segments().and_then(|mut parts| parts.next_back()).map(decode);
    named.filter(|name| !name.is_empty()).or_else(last).and_then(|name| clean_name(&name))
}

/// The film's place on the web, while it is being fetched.
pub struct Web {
    client: Client,
    address: Url,
    /// Where the address led to last. Asking there saves a detour every time.
    leads_to: Mutex<Option<Url>>,
    /// The piece every connection is at, and the one its run ends before.
    runs: Mutex<HashMap<usize, (usize, usize)>>,
    /// Things that went wrong since the last byte came, and how many of them were a clear no.
    failures: AtomicU32,
    refusals: AtomicU32,
    /// The site only gives the film from start to end.
    from_the_start: AtomicBool,
    has_changed: AtomicBool,
}

impl Web {
    pub fn new(client: Client, address: &str) -> anyhow::Result<Self> {
        Ok(Self {
            client,
            address: Url::parse(address)?,
            leads_to: Mutex::default(),
            runs: Mutex::default(),
            failures: AtomicU32::new(0),
            refusals: AtomicU32::new(0),
            from_the_start: AtomicBool::new(false),
            has_changed: AtomicBool::new(false),
        })
    }

    pub fn has_ended(&self) -> bool {
        self.refusals.load(Relaxed) >= REFUSALS
    }

    /// The film there is another one now.
    pub fn has_changed(&self) -> bool {
        self.has_changed.load(Relaxed)
    }

    pub fn is_silent(&self) -> bool {
        self.failures.load(Relaxed) >= CONNECTIONS as u32
    }

    /// Fetches until the film is whole, is taken away, or cannot be had any more. `all` is false while the
    /// viewer has not decided yet: then only what a look at the film needs is fetched.
    pub async fn pull(self: &Arc<Self>, swarm: &Arc<Swarm>, all: &Arc<AtomicBool>) {
        let mut work = JoinSet::new();
        for me in 0..CONNECTIONS {
            let (web, swarm, all) = (self.clone(), swarm.clone(), all.clone());
            work.spawn(async move {
                let mut waits = 0;
                while !swarm.is_whole() && !swarm.over.load(Relaxed) && !web.has_ended() && !web.has_changed() {
                    let rests = swarm.paused.load(Relaxed) || swarm.problem().is_some();
                    let run = if rests { None } else { web.next_run(me, &swarm, all.load(Relaxed)) };
                    let Some((first, last)) = run else {
                        sleep(Duration::from_millis(200)).await;
                        continue;
                    };
                    let fetched = web.fetch(me, &swarm, first, last).await;
                    web.runs.lock().unwrap().remove(&me);
                    if fetched.is_ok() {
                        waits = 0;
                        continue;
                    }
                    web.failures.fetch_add(1, Relaxed);
                    *web.leads_to.lock().unwrap() = None;
                    waits = (waits + 1).min(4);
                    let until = Duration::from_millis(500 << waits);
                    let _ = timeout(until, async { while !swarm.over.load(Relaxed) { sleep(Duration::from_millis(100)).await } }).await;
                }
            });
        }
        while work.join_next().await.is_some() {}
    }

    /// The next pieces for this connection. They are taken until `fetch` is done with them.
    fn next_run(&self, me: usize, swarm: &Swarm, all: bool) -> Option<(usize, usize)> {
        let have = swarm.haves();
        let mut runs = self.runs.lock().unwrap();
        if self.from_the_start.load(Relaxed) {
            return (me == 0 && all).then(|| (0, have.len())).inspect(|run| {
                runs.insert(me, *run);
            });
        }
        let run = choose(&have, &runs, swarm.wanted(), all)?;
        // Whoever was going to come to this piece later stops before it now.
        for (at, end) in runs.values_mut() {
            if *at < run.0 && run.0 < *end {
                *end = run.0;
            }
        }
        runs.insert(me, run);
        Some(run)
    }

    async fn fetch(&self, me: usize, swarm: &Arc<Swarm>, first: usize, last: usize) -> anyhow::Result<()> {
        let Pieces { size, piece, .. } = swarm.pieces;
        let begin = first as u64 * piece;
        let to = self.leads_to.lock().unwrap().clone().unwrap_or_else(|| self.address.clone());
        let mut asks = self.client.get(to).header(ACCEPT_ENCODING, "identity");
        if !self.from_the_start.load(Relaxed) {
            asks = asks.header(RANGE, format!("bytes={begin}-{}", (last as u64 * piece).min(size) - 1));
        }
        let answer = asks.send().await?;
        self.check(&answer, begin, size)?;
        *self.leads_to.lock().unwrap() = Some(answer.url().clone());
        self.take(me, swarm, first, answer).await
    }

    fn check(&self, answer: &Response, begin: u64, size: u64) -> anyhow::Result<()> {
        if is_refusal(answer.status()) {
            // Only the address the viewer gave can end. Where it led to may simply have moved.
            if self.leads_to.lock().unwrap().is_none() {
                self.refusals.fetch_add(1, Relaxed);
            }
            bail!("refused");
        }
        let answer = answer.error_for_status_ref()?;
        let is = if answer.status() == StatusCode::PARTIAL_CONTENT { total(answer.headers()) } else { answer.content_length() };
        if is.is_some_and(|is| is != size) || answer.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            // A page that says "please wait" also has another size.
            if !header(answer.headers(), CONTENT_TYPE.as_str()).starts_with("text/") {
                self.has_changed.store(true, Relaxed);
            }
            bail!("another size");
        }
        if answer.status() != StatusCode::PARTIAL_CONTENT {
            self.from_the_start.store(true, Relaxed);
            // These bytes are the start of the film, whatever was asked for.
            if begin > 0 {
                bail!("only from the start");
            }
        }
        let starts = header(answer.headers(), CONTENT_RANGE.as_str()).trim_start_matches("bytes ").split('-').next().and_then(|at| at.parse().ok());
        if answer.status() == StatusCode::PARTIAL_CONTENT && starts != Some(begin) {
            bail!("another part than the one asked for");
        }
        Ok(())
    }

    async fn take(&self, me: usize, swarm: &Arc<Swarm>, first: usize, mut answer: Response) -> anyhow::Result<()> {
        let mut index = first;
        let mut bytes = Vec::with_capacity(swarm.pieces.length(index));
        while let Some(chunk) = answer.chunk().await? {
            self.failures.store(0, Relaxed);
            self.refusals.store(0, Relaxed);
            let mut chunk = &chunk[..];
            while !chunk.is_empty() {
                let room = swarm.pieces.length(index) - bytes.len();
                let (now, later) = chunk.split_at(room.min(chunk.len()));
                bytes.extend_from_slice(now);
                chunk = later;
                if bytes.len() < swarm.pieces.length(index) {
                    continue;
                }
                let (to, whole) = (swarm.clone(), std::mem::take(&mut bytes));
                spawn_blocking(move || to.keep(index, &whole)).await?;
                index += 1;
                let mut runs = self.runs.lock().unwrap();
                let run = runs.get_mut(&me).ok_or_else(|| anyhow!("no run"))?;
                run.0 = index;
                if index >= run.1 {
                    return Ok(());
                }
            }
            if swarm.paused.load(Relaxed) || swarm.over.load(Relaxed) || swarm.problem().is_some() || self.is_needed_elsewhere(me, swarm) {
                return Ok(());
            }
        }
        bail!("it ended too early")
    }

    /// The player waits for a piece nobody is fetching. The connection that is furthest away from it goes there.
    fn is_needed_elsewhere(&self, me: usize, swarm: &Swarm) -> bool {
        let (cursor, window) = swarm.wanted();
        if window == 0 || self.from_the_start.load(Relaxed) {
            return false;
        }
        let have = swarm.haves();
        let Some(next) = (cursor..have.len().min(cursor + window)).find(|i| !have[*i]) else { return false };
        let runs = self.runs.lock().unwrap();
        let away = |at: usize| if at >= next { at - next } else { have.len() + next - at };
        let is_coming = runs.values().any(|(at, _)| *at == next);
        !is_coming && runs.len() == CONNECTIONS && runs.iter().max_by_key(|(_, (at, _))| away(*at)).is_some_and(|(who, _)| *who == me)
    }
}

/// The first and the last piece, then what is played next, then the rest from there on, then what was jumped over.
fn choose(have: &[bool], runs: &HashMap<usize, (usize, usize)>, (cursor, window): (usize, usize), all: bool) -> Option<(usize, usize)> {
    let count = have.len();
    let is_taken = |i: usize| runs.values().any(|(at, end)| (*at..*end).contains(&i));
    let is_free = |i: usize| !have[i] && !is_taken(i);
    let from = |first: usize, most: usize| (first, (first..count.min(first + most)).take_while(|i| is_free(*i)).last().map_or(first + 1, |last| last + 1));
    if window > 0 {
        if let Some(end) = [0, count - 1].into_iter().find(|i| is_free(*i)) {
            return Some((end, end + 1));
        }
        let soon = cursor..count.min(cursor + window);
        // Somebody may have it at the end of a long run, but it is needed now.
        if let Some(next) = soon.clone().find(|i| !have[*i]).filter(|next| !runs.values().any(|(at, _)| at == next)) {
            let end = runs.values().find(|(at, end)| (*at..*end).contains(&next)).map_or_else(|| from(next, WATCHED).1, |(_, end)| *end);
            return Some((next, end.min(next + WATCHED)));
        }
        if let Some(next) = soon.clone().find(|i| is_free(*i)) {
            return Some(from(next, WATCHED));
        }
    }
    if !all {
        return None;
    }
    let most = if window > 0 { WATCHED } else { UNWATCHED };
    (cursor..count).chain(0..cursor).find(|i| is_free(*i)).map(|next| from(next, most))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_needed_comes_first() {
        let mut have = vec![false; 200];
        let mut runs = HashMap::new();
        let mut next = |have: &[bool], me, wanted, all| {
            let run = choose(have, &runs, wanted, all);
            run.map(|run| runs.insert(me, run));
            run
        };
        assert_eq!(next(&have, 0, (0, 20), true), Some((0, 1)));
        assert_eq!(next(&have, 1, (0, 20), true), Some((199, 200)));
        assert_eq!(next(&have, 2, (0, 20), true), Some((1, 9)));
        assert_eq!(next(&have, 3, (0, 20), true), Some((9, 17)));
        have[0] = true;
        have[199] = true;
        // The viewer jumps into what somebody would have reached later.
        assert_eq!(next(&have, 0, (12, 20), true), Some((12, 17)));
        assert_eq!(next(&have, 1, (12, 20), true), Some((17, 25)));
        // Nobody watches and nothing is decided.
        assert_eq!(choose(&have, &HashMap::new(), (0, 0), false), None);
        assert_eq!(choose(&have, &HashMap::new(), (0, 0), true), Some((1, 65)));
    }

    #[test]
    fn names_from_the_site() {
        let name = |said: &str, address: &str| {
            let mut headers = HeaderMap::new();
            if !said.is_empty() {
                headers.insert(CONTENT_DISPOSITION, said.parse().unwrap());
            }
            file_name(&headers, &Url::parse(address).unwrap())
        };
        assert_eq!(name("", "https://a.org/x/Big%20Film.mp4?key=1").as_deref(), Some("Big Film.mp4"));
        assert_eq!(name("attachment; filename=\"Salt; Light.mkv\"; size=3", "https://a.org/x").as_deref(), Some("Salt; Light.mkv"));
        assert_eq!(name("attachment; filename=a.mkv; filename*=UTF-8''%C3%89t%C3%A9.mkv", "https://a.org/").as_deref(), Some("Été.mkv"));
        assert_eq!(name("inline; filename=\"../../x.mkv\"", "https://a.org/").as_deref(), Some("x.mkv"));
        assert_eq!(name("", "https://a.org/"), None);
    }
}
