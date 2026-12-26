//! The host's side of automatic quality: which parts of the lighter copies are made, when, and who hands them out.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::Result;
use blake3::Hash;
use iroh::EndpointId;
use tokio::sync::Notify;
use tokio::task::{spawn_blocking, JoinHandle};
use tokio::time::timeout;

use crate::maker::{self, Source};
use crate::wire::{Beside, Rung, PART};

/// Parts made ahead of the friend who is furthest: ten minutes.
const AHEAD: u32 = 150;
/// A part this close to the one being made is waited for. Anything else begins a new run there.
const NEAR: u32 = 40;
/// How long somebody may wait for a part that is being made.
const PATIENCE: Duration = Duration::from_secs(20);
/// Slower than this, against playing speed, there is one quality too many.
const TOO_SLOW: f64 = 1.3;
/// Below this much free disk space only the last half hour is kept.
const ROOM: u64 = 10 << 30;
const HALF_HOUR: u32 = 450;

/// Parts on the disk, each with its fingerprint. They are gone when it is dropped.
pub struct Shelf {
    folder: PathBuf,
    have: Mutex<HashMap<(u8, u32), Hash>>,
}

impl Shelf {
    pub fn new(folder: PathBuf) -> Result<Self> {
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder)?;
        Ok(Self { folder, have: Mutex::default() })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub async fn put(self: &Arc<Self>, rung: u8, index: u32, bytes: Vec<u8>) -> Result<()> {
        let me = self.clone();
        spawn_blocking(move || {
            let hash = blake3::hash(&bytes);
            std::fs::write(me.folder.join(format!("{rung}-{index}")), bytes)?;
            me.have.lock().unwrap().insert((rung, index), hash);
            Ok(())
        })
        .await?
    }

    pub async fn get(self: &Arc<Self>, rung: u8, index: u32) -> Result<Vec<u8>> {
        Ok(tokio::fs::read(self.folder.join(format!("{rung}-{index}"))).await?)
    }

    pub fn hash(&self, rung: u8, index: u32) -> Option<Hash> {
        self.have.lock().unwrap().get(&(rung, index)).copied()
    }

    fn drop_before(&self, first: u32) {
        self.have.lock().unwrap().retain(|(rung, index), _| {
            let stays = *index >= first;
            if !stays {
                let _ = std::fs::remove_file(self.folder.join(format!("{rung}-{index}")));
            }
            stays
        });
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The lighter copies of one film.
pub struct Copies {
    tool: PathBuf,
    source: Source,
    pub rungs: Vec<Rung>,
    parts: u32,
    shelf: Arc<Shelf>,
    now: Mutex<Now>,
    news: Notify,
    /// Filled once the subtitles inside the film have been read out.
    pub words: tokio::sync::OnceCell<Vec<Beside>>,
}

#[derive(Default)]
struct Now {
    work: Option<JoinHandle<()>>,
    /// Where the run began, and the next part of the slowest quality.
    from: u32,
    next: Vec<u32>,
    /// The furthest part anybody asked for.
    wanted: u32,
    /// Which way of making them works here.
    way: usize,
    /// How many of the qualities are made. Fewer on a slow computer.
    active: usize,
    /// Nothing works here.
    failed: bool,
    /// Who fetched a part, and so can pass it on.
    holders: HashMap<(u8, u32), Vec<EndpointId>>,
    allowed: HashSet<EndpointId>,
    /// When somebody last asked for a part.
    asked: Option<Instant>,
    /// How many parts a friend was asked to pass on lately.
    passes: HashMap<EndpointId, u32>,
}

/// What a friend gets who asks for a part.
pub enum Answer {
    Part(u8, Vec<u8>),
    /// A friend has it, or is just getting it.
    Elsewhere(u8, EndpointId, Hash),
    Nothing,
}

impl Copies {
    pub fn new(tool: PathBuf, source: Source, rungs: Vec<Rung>, duration: f64, folder: PathBuf) -> Result<Arc<Self>> {
        let now = Now { active: rungs.len(), ..Now::default() };
        Ok(Arc::new(Self { tool, source, rungs, parts: parts(duration), shelf: Arc::new(Shelf::new(folder)?), now: Mutex::new(now), news: Notify::new(), words: Default::default() }))
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap()
    }

    pub fn allow(&self, who: EndpointId) {
        self.now().allowed.insert(who);
    }

    pub fn allows(&self, who: &EndpointId) -> bool {
        self.now().allowed.contains(who)
    }

    /// This friend left the party. Without anybody left nothing more is made.
    pub fn left(&self, who: &EndpointId) {
        let mut now = self.now();
        now.allowed.remove(who);
        if now.allowed.is_empty() {
            now.asked = None;
            now.work.take().inspect(|work| work.abort());
        }
    }

    /// Somebody is watching them.
    pub fn are_used(&self) -> bool {
        self.now().asked.is_some_and(|at| at.elapsed() < Duration::from_secs(60))
    }

    /// How often a friend was sent to another friend.
    fn passed_on(&self) -> u32 {
        self.now().passes.values().sum()
    }

    /// Reads the subtitles out of the film, once.
    pub async fn read_words(&self, tracks: &[(usize, String, bool)], stem: &str) {
        let read = || maker::subtitles(&self.tool, &self.source.path, tracks, stem, self.shelf.folder());
        let found = self.words.get_or_init(|| async { read().await.unwrap_or_else(|error| { eprintln!("the subtitles inside the film were not read: {error}"); vec![] }) }).await;
        // Kept in memory from here on.
        for words in found {
            let _ = std::fs::remove_file(self.shelf.folder().join(&words.name));
        }
    }

    /// The part in this quality, or in the best one below it that is being made.
    pub async fn part(self: &Arc<Self>, who: EndpointId, rung: u8, index: u32, only_from_me: bool) -> Answer {
        if index >= self.parts || rung as usize >= self.rungs.len() {
            return Answer::Nothing;
        }
        self.now().asked = Some(Instant::now());
        let until = Instant::now() + PATIENCE;
        let found = loop {
            let news = self.news.notified();
            let rung = rung.min(self.now().active.max(1) as u8 - 1);
            if let Some(hash) = self.shelf.hash(rung, index) {
                break Some((rung, hash));
            }
            if self.now().failed || Instant::now() > until {
                break None;
            }
            self.want(index);
            let _ = timeout(Duration::from_millis(500), news).await;
        };
        let Some((rung, hash)) = found else { return Answer::Nothing };
        {
            let mut now = self.now();
            now.wanted = now.wanted.max(index);
            let Now { holders, passes, .. } = &mut *now;
            let holders = holders.entry((rung, index)).or_default();
            let busy = |who: &EndpointId| passes.get(who).copied().unwrap_or(0);
            // The one who passed on the least. It costs this line nothing.
            let holder = holders.iter().filter(|holder| **holder != who).min_by_key(|holder| busy(holder)).copied();
            if !holders.contains(&who) {
                holders.push(who);
            }
            if let Some(holder) = holder.filter(|_| !only_from_me) {
                *passes.entry(holder).or_default() += 1;
                return Answer::Elsewhere(rung, holder, hash);
            }
        }
        self.news.notify_waiters();
        self.shelf.get(rung, index).await.map_or(Answer::Nothing, |bytes| Answer::Part(rung, bytes))
    }

    /// Sees to it that this part is made soon.
    fn want(self: &Arc<Self>, index: u32) {
        let mut now = self.now();
        let is_running = now.work.as_ref().is_some_and(|work| !work.is_finished());
        let next = now.next.iter().copied().min().unwrap_or(0);
        // A jump back asks for less, and the run must not rest for the sake of an old place.
        now.wanted = index.max(if is_running && index >= now.from { now.wanted } else { 0 });
        if is_running && (now.from..=next + NEAR).contains(&index) && index >= next.saturating_sub(1) {
            return;
        }
        if let Some(work) = now.work.take() {
            work.abort();
        }
        let active = now.active;
        (now.from, now.next) = (index, vec![index; active]);
        // Up to the parts an earlier run has left.
        let to = (index + 1..self.parts).find(|at| (0..active as u8).all(|rung| self.shelf.hash(rung, *at).is_some())).unwrap_or(self.parts);
        let me = self.clone();
        now.work = Some(tokio::spawn(async move { me.run(index, to).await }));
    }

    async fn run(self: Arc<Self>, from: u32, to: u32) {
        let ways = maker::ways(self.source.is_hdr);
        let (way, active) = { let now = self.now(); (now.way, now.active) };
        let began = Instant::now();
        let me = self.clone();
        let keep = move |rung: usize, index: u32, bytes: Vec<u8>| {
            let me = me.clone();
            async move { me.keep(rung, index, bytes, began).await }
        };
        let Some(chosen) = ways.get(way) else { return };
        let made = maker::make(&self.tool, chosen, &self.source, &self.rungs[..active], from, to, keep).await;
        let mut now = self.now();
        if let Err(error) = made {
            let has_begun = now.next.iter().any(|next| *next > from + 2);
            eprintln!("lighter copies, way {way}: {error:#}");
            if !has_begun {
                // This computer cannot do it that way. The next question tries another.
                now.way += 1;
                now.failed = now.way >= ways.len();
            }
        }
        now.work = None;
        drop(now);
        self.news.notify_waiters();
    }

    /// Takes a part that is ready. Waits here while enough is ready, and then ffmpeg waits as well.
    async fn keep(self: Arc<Self>, rung: usize, index: u32, bytes: Vec<u8>, began: Instant) {
        if let Err(error) = self.shelf.put(rung as u8, index, bytes).await {
            eprintln!("a part could not be kept: {error}");
            return;
        }
        let slow = {
            let mut now = self.now();
            now.next[rung] = index + 1;
            let done = now.next.iter().min().map_or(0, |next| next - now.from);
            let speed = done as f64 * PART / began.elapsed().as_secs_f64();
            // Long enough to tell, and before the first rest.
            let is_slow = rung == 0 && (8..=NEAR).contains(&done) && speed < TOO_SLOW && now.active > 1;
            if is_slow {
                now.active -= 1;
                eprintln!("lighter copies are made at {speed:.1} times playing speed. One quality fewer: {}", now.active);
            }
            is_slow
        };
        self.news.notify_waiters();
        if slow {
            // The next question begins a run with fewer. This one ends with the task it is in.
            if let Some(work) = self.now().work.take() {
                work.abort();
            }
            return;
        }
        if rung == 0 && index % 25 == 0 && fs4::available_space(self.shelf.folder()).is_ok_and(|free| free < ROOM) {
            self.shelf.drop_before(index.saturating_sub(HALF_HOUR));
        }
        loop {
            let news = self.news.notified();
            if index < self.now().wanted + AHEAD {
                return;
            }
            let _ = timeout(Duration::from_secs(2), news).await;
        }
    }
}

impl Drop for Copies {
    fn drop(&mut self) {
        if let Some(work) = self.now().work.take() {
            work.abort();
        }
    }
}

/// How many parts a film of this many seconds has. A last one with less than a second in it is left out:
/// the picture often ends a little before the sound, and then that part would never come.
pub fn parts(duration: f64) -> u32 {
    ((duration - 1.0) / PART).ceil().max(1.0) as u32
}

impl crate::Share {
    /// How many parts of the lighter copies went from friend to friend, and not over this line.
    pub fn passed_on(&self, id: &str) -> u32 {
        self.state().copies.get(id).map_or(0, |copies| copies.passed_on())
    }
}
