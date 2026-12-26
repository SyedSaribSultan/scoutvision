//! One film going round between friends. The receiver says what it has, the SENDER picks the piece the fewest
//! others have, so two friends never get the same one early.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::EndpointId;
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

use crate::film::{fingerprint, pack, read_at, unpack, write_at, Pieces};
use crate::limit::Limit;
use crate::wire::PIECE;

const NONE: u32 = u32::MAX;
/// Pieces asked for at once on every link.
const AT_ONCE: usize = 3;
/// Speed is measured over this long.
const MEASURED: Duration = Duration::from_secs(10);
/// A piece that takes longer than this is given up. The friend's internet is gone.
const LONGEST: Duration = Duration::from_secs(90);

pub struct Swarm {
    pub id: String,
    pub pieces: Pieces,
    file: File,
    /// Says on disk which pieces are here. None for a film that is whole.
    note: Option<PathBuf>,
    now: Mutex<Now>,
    /// A piece arrived, or something else a waiting reader wants to know.
    pub changed: Notify,
    limit: Arc<Limit>,
    pub paused: AtomicBool,
    /// Waits for a moment, because something else needs the line more.
    pub held: AtomicBool,
    /// Set for good when the film is removed or moves into the library.
    pub over: AtomicBool,
}

struct Now {
    have: Vec<bool>,
    count: usize,
    /// How often a piece is on its way right now, and since when.
    flying: Vec<(u8, Instant)>,
    /// What others have, as they last said, together with what we sent since.
    known: HashMap<EndpointId, Vec<bool>>,
    /// Who may ask for pieces.
    allowed: HashSet<EndpointId>,
    /// Those of them who watch a lighter copy and do not wait for the film itself.
    guests: HashSet<EndpointId>,
    finished: HashSet<EndpointId>,
    /// Seconds a piece takes from each sender.
    speeds: HashMap<EndpointId, f64>,
    /// The piece the player reads next, and how many after it are due soon. 0 while nobody watches.
    cursor: usize,
    window: usize,
    /// Pieces the player uses up in a second.
    pace: f64,
    came: VecDeque<(Instant, usize)>,
    went: VecDeque<(Instant, usize)>,
    problem: Option<std::io::ErrorKind>,
}

impl Swarm {
    pub fn new(id: String, pieces: Pieces, file: File, note: Option<PathBuf>, limit: Arc<Limit>) -> Arc<Self> {
        let count = pieces.count();
        let have = match &note {
            None => vec![true; count],
            Some(note) => std::fs::read(note).map_or(vec![false; count], |bytes| unpack(&bytes, count)),
        };
        let now = Now {
            count: have.iter().filter(|x| **x).count(),
            have,
            flying: vec![(0, Instant::now()); count],
            known: HashMap::new(),
            allowed: HashSet::new(),
            guests: HashSet::new(),
            finished: HashSet::new(),
            speeds: HashMap::new(),
            cursor: 0,
            window: 0,
            pace: 0.0,
            came: VecDeque::new(),
            went: VecDeque::new(),
            problem: None,
        };
        Arc::new(Self {
            id,
            pieces,
            file,
            note,
            now: Mutex::new(now),
            changed: Notify::new(),
            limit,
            paused: AtomicBool::new(false),
            held: AtomicBool::new(false),
            over: AtomicBool::new(false),
        })
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap()
    }

    // What the rest of the app asks.

    pub fn is_whole(&self) -> bool {
        self.now().count == self.pieces.count()
    }

    /// 0 to 1.
    pub fn have(&self) -> f64 {
        self.now().count as f64 / self.pieces.count() as f64
    }

    /// Bytes a second over the last while: those that came, and those that went out.
    pub fn speeds(&self) -> (f64, f64) {
        let mut now = self.now();
        let Now { came, went, .. } = &mut *now;
        (speed(came), speed(went))
    }

    /// Without a gap from this byte on, in bytes.
    pub fn ahead_of(&self, byte: u64) -> u64 {
        let now = self.now();
        let first = (byte / self.pieces.piece) as usize;
        let last = (first..now.have.len()).find(|i| !now.have[*i]).unwrap_or(now.have.len());
        (last as u64 * self.pieces.piece).min(self.pieces.size).saturating_sub(byte)
    }

    /// The parts that are here, as fractions of the file, for the pale part of the timeline.
    pub fn spans(&self) -> Vec<(f64, f64)> {
        let now = self.now();
        let count = now.have.len() as f64;
        let mut spans: Vec<(f64, f64)> = vec![];
        for (index, _) in now.have.iter().enumerate().filter(|(_, have)| **have) {
            let (from, to) = (index as f64 / count, (index + 1) as f64 / count);
            match spans.last_mut().filter(|last| last.1 >= from - 1e-9) {
                Some(last) => last.1 = to,
                None => spans.push((from, to)),
            }
        }
        spans
    }

    pub fn haves(&self) -> Vec<bool> {
        self.now().have.clone()
    }

    /// The piece the player reads next, and how many are due soon. 0 while nobody watches.
    pub fn wanted(&self) -> (usize, usize) {
        let now = self.now();
        (now.cursor, now.window)
    }

    /// What keeps pieces from being written, such as a full disk.
    pub fn problem(&self) -> Option<std::io::ErrorKind> {
        self.now().problem
    }

    pub fn clear_problem(&self) {
        self.now().problem = None;
    }

    /// The bytes that nobody but the owner has yet. At 0 the owner may leave.
    pub fn only_here(&self) -> u64 {
        let now = self.now();
        let wanting = now.allowed.iter().any(|who| !now.finished.contains(who) && !now.guests.contains(who));
        if !wanting {
            return 0;
        }
        let alone = (0..now.have.len()).filter(|i| !now.known.values().any(|has| has[*i])).count();
        alone as u64 * self.pieces.piece
    }

    pub fn allow(&self, who: impl IntoIterator<Item = EndpointId>) {
        self.now().allowed.extend(who);
    }

    /// Whether this friend waits for the film itself.
    pub fn waits_for_it(&self, who: EndpointId, waits: bool) {
        let mut now = self.now();
        if waits { now.guests.remove(&who) } else { now.guests.insert(who) };
    }

    pub fn allows(&self, who: &EndpointId) -> bool {
        self.now().allowed.contains(who)
    }

    pub fn allowed(&self) -> Vec<EndpointId> {
        self.now().allowed.iter().copied().collect()
    }

    /// Everybody who may have the film has it.
    pub fn everyone_has_it(&self) -> bool {
        let now = self.now();
        now.allowed.iter().all(|who| now.finished.contains(who) || now.guests.contains(who))
    }

    pub fn finished(&self, who: EndpointId) {
        let mut now = self.now();
        now.finished.insert(who);
        now.known.insert(who, vec![true; self.pieces.count()]);
    }

    /// The player reads here. `pace` is bytes a second.
    pub fn watch(&self, byte: u64, pace: f64) {
        let mut now = self.now();
        now.cursor = ((byte / self.pieces.piece) as usize).min(self.pieces.count() - 1);
        now.pace = pace / self.pieces.piece as f64;
        // About two minutes of film are due soon.
        now.window = ((now.pace * 120.0) as usize).max(8);
    }

    pub fn stop_watching(&self) {
        let mut now = self.now();
        (now.cursor, now.window, now.pace) = (0, 0, 0.0);
    }

    /// Reads from a piece once it is here.
    pub async fn read(self: &Arc<Self>, byte: u64, length: usize) -> Result<Vec<u8>> {
        let index = (byte / self.pieces.piece) as usize;
        loop {
            let changed = self.changed.notified();
            if self.over.load(Relaxed) {
                bail!("the film is gone");
            }
            if self.now().have[index] {
                break;
            }
            // Asked again now and then, in case the news slipped by.
            let _ = timeout(Duration::from_millis(500), changed).await;
        }
        let end = ((index as u64 + 1) * self.pieces.piece).min(self.pieces.size);
        self.from_disk(byte, length.min((end - byte) as usize)).await
    }

    async fn from_disk(self: &Arc<Self>, byte: u64, length: usize) -> Result<Vec<u8>> {
        let me = self.clone();
        let read = tokio::task::spawn_blocking(move || {
            let mut bytes = vec![0; length];
            read_at(&me.file, &mut bytes, byte).map(|()| bytes)
        });
        Ok(read.await??)
    }

    /// Compares everything on disk once more. Returns false when some pieces have to come again.
    /// A film from the web has no fingerprints to compare with.
    pub fn check_again(&self) -> std::io::Result<bool> {
        if self.pieces.hashes.is_empty() {
            return self.file.sync_all().map(|()| true);
        }
        let mut bytes = vec![];
        let mut good = true;
        for index in 0..self.pieces.count() {
            bytes.resize(self.pieces.length(index), 0);
            read_at(&self.file, &mut bytes, index as u64 * self.pieces.piece)?;
            if fingerprint(&bytes) != self.pieces.hashes[index] {
                let mut now = self.now();
                now.have[index] = false;
                now.count -= 1;
                good = false;
            }
        }
        if good {
            self.file.sync_all()?;
        } else {
            self.write_note()?;
        }
        Ok(good)
    }

    fn write_note(&self) -> std::io::Result<()> {
        // Held while writing, so that an older note never lands on a newer one.
        let now = self.now();
        match &self.note {
            Some(note) => std::fs::write(note, pack(&now.have)),
            None => Ok(()),
        }
    }

    // Sending.

    /// Answers one request for a piece.
    pub async fn give(self: &Arc<Self>, who: EndpointId, mut to: SendStream, mut from: RecvStream) -> Result<()> {
        let asked = from.read_to_end(8 + self.pieces.count() / 8 + 1).await?;
        if asked.len() < 8 {
            bail!("a request is too short");
        }
        let cursor = u32::from_le_bytes(asked[..4].try_into()?) as usize;
        let window = u32::from_le_bytes(asked[4..8].try_into()?) as usize;
        let theirs = unpack(&asked[8..], self.pieces.count());
        let picked = if self.paused.load(Relaxed) || self.over.load(Relaxed) { None } else { self.pick(who, cursor, window, theirs) };
        to.write_all(&picked.map_or(NONE, |index| index as u32).to_le_bytes()).await?;
        if let Some(index) = picked {
            let sent = self.send(index, &mut to).await;
            if sent.is_err() {
                if let Some(has) = self.now().known.get_mut(&who) {
                    has[index] = false;
                }
            }
            sent?;
        }
        to.finish()?;
        Ok(())
    }

    async fn send(self: &Arc<Self>, index: usize, to: &mut SendStream) -> Result<()> {
        let bytes = self.from_disk(index as u64 * self.pieces.piece, self.pieces.length(index)).await?;
        for part in bytes.chunks(64 << 10) {
            self.limit.wait(part.len()).await;
            to.write_all(part).await?;
            self.now().went.push_back((Instant::now(), part.len()));
        }
        Ok(())
    }

    /// What is about to be played first. After that the piece the fewest others have. Ties go to the earliest.
    fn pick(&self, who: EndpointId, cursor: usize, window: usize, theirs: Vec<bool>) -> Option<usize> {
        let mut now = self.now();
        let count = now.have.len();
        let cursor = cursor.min(count);
        now.known.insert(who, theirs);
        let picked = {
            let Now { have, known, .. } = &*now;
            let held = |i: usize| known.iter().filter(|(other, has)| **other != who && has[i]).count();
            let best = |from: usize, to: usize| {
                (from..to.min(count)).filter(|i| have[*i] && !known[&who][*i]).min_by_key(|i| held(*i))
            };
            // A player looks at the first and the last bytes before anything else.
            let ends = || best(0, 1).or_else(|| best(count - 1, count)).filter(|_| window > 0);
            ends().or_else(|| best(cursor, cursor.saturating_add(window))).or_else(|| best(cursor, count)).or_else(|| best(0, cursor))?
        };
        now.known.get_mut(&who)?[picked] = true;
        Some(picked)
    }

    // Receiving.

    /// Fetches pieces over one link until the film is whole or the link breaks.
    pub async fn pull(self: &Arc<Self>, link: &Connection) -> Result<()> {
        let mut work = tokio::task::JoinSet::new();
        for _ in 0..AT_ONCE {
            let (me, link) = (self.clone(), link.clone());
            work.spawn(async move {
                let mut takes = 0.0;
                while !me.is_whole() && !me.over.load(Relaxed) {
                    if me.paused.load(Relaxed) || me.held.load(Relaxed) || me.problem().is_some() {
                        sleep(Duration::from_millis(300)).await;
                    } else {
                        me.fetch(&link, &mut takes).await?;
                    }
                }
                anyhow::Ok(())
            });
        }
        while let Some(ended) = work.join_next().await {
            ended??;
        }
        Ok(())
    }

    /// The pieces not to send now, and from where on.
    fn request(&self, takes: f64) -> (Vec<bool>, usize, usize, bool) {
        let now = self.now();
        let best = now.speeds.values().copied().fold(f64::MAX, f64::min).max(0.3);
        // Only a sender known to be quick may be asked for a piece that is already on its way.
        let quick = takes > 0.0 && takes <= 3.0 * best;
        let soon = now.cursor..now.cursor + now.window / 2;
        let mut not: Vec<bool> = (0..now.have.len())
            .map(|i| {
                let (flying, since) = now.flying[i];
                let late = quick && soon.contains(&i) && flying == 1 && since.elapsed().as_secs_f64() > 2.0 * best;
                now.have[i] || (flying > 0 && !late)
            })
            .collect();
        if quick && not.iter().all(|x| *x) {
            // The last few are all on their way. One slow link must not hold up the end.
            not = (0..now.have.len()).map(|i| now.have[i] || now.flying[i].0 > 1).collect();
        }
        // A slow sender is only asked for pieces it can deliver in time.
        let behind = if now.pace > 0.0 && takes > 3.0 * best { ((takes * 1.5 * now.pace) as usize).max(now.window) } else { 0 };
        (not, now.cursor + behind, now.window, quick)
    }

    async fn fetch(self: &Arc<Self>, link: &Connection, takes: &mut f64) -> Result<()> {
        let (not, cursor, window, quick) = self.request(*takes);
        let (mut to, mut from) = link.open_bi().await?;
        let asked = Instant::now();
        to.write_all(&[PIECE]).await?;
        to.write_all(self.id.as_bytes()).await?;
        to.write_all(&(cursor as u32).to_le_bytes()).await?;
        to.write_all(&(window as u32).to_le_bytes()).await?;
        to.write_all(&pack(&not)).await?;
        to.finish()?;
        let mut index = [0; 4];
        timeout(LONGEST, from.read_exact(&mut index)).await??;
        let index = u32::from_le_bytes(index);
        if index == NONE {
            // Nothing new there. Something may turn up as others pass their pieces on.
            sleep(Duration::from_millis(250)).await;
            return Ok(());
        }
        let index = index as usize;
        if index >= self.pieces.count() {
            bail!("a piece that does not exist");
        }
        {
            let mut now = self.now();
            if now.have[index] || now.flying[index].0 >= if quick { 2 } else { 1 } {
                drop(now);
                let _ = from.stop(0u32.into());
                return Ok(());
            }
            now.flying[index].0 += 1;
            now.flying[index].1 = Instant::now();
        }
        let came = timeout(LONGEST, from.read_to_end(self.pieces.piece as usize)).await;
        let took = asked.elapsed().as_secs_f64();
        *takes = if *takes == 0.0 { took } else { *takes * 0.7 + took * 0.3 };
        {
            let mut now = self.now();
            now.flying[index].0 -= 1;
            now.speeds.insert(link.remote_id(), *takes);
        }
        let me = self.clone();
        let bytes = came??;
        let kept = tokio::task::spawn_blocking(move || me.keep(index, &bytes)).await?;
        if !kept {
            link.close(1u32.into(), b"bad piece");
            bail!("bad piece");
        }
        Ok(())
    }

    /// Checks a piece and writes it. The note comes after the piece, so it never promises too much.
    pub fn keep(&self, index: usize, bytes: &[u8]) -> bool {
        if bytes.len() != self.pieces.length(index) || self.pieces.hashes.get(index).is_some_and(|hash| fingerprint(bytes) != *hash) {
            return false;
        }
        if self.now().have[index] {
            return true;
        }
        let written = write_at(&self.file, bytes, index as u64 * self.pieces.piece);
        {
            let mut now = self.now();
            now.came.push_back((Instant::now(), bytes.len()));
            match &written {
                Ok(()) if !now.have[index] => {
                    now.have[index] = true;
                    now.count += 1;
                }
                Ok(()) => {}
                Err(error) => now.problem = Some(error.kind()),
            }
        }
        if written.is_ok() {
            if let Err(error) = self.write_note() {
                self.now().problem = Some(error.kind());
            }
        }
        self.changed.notify_waiters();
        true
    }

    /// Forgets how quick a sender was, once it is gone.
    pub fn lost(&self, who: &EndpointId) {
        self.now().speeds.remove(who);
    }
}

fn speed(amounts: &mut VecDeque<(Instant, usize)>) -> f64 {
    while amounts.front().is_some_and(|(at, _)| at.elapsed() > MEASURED) {
        amounts.pop_front();
    }
    let Some((first, _)) = amounts.front() else { return 0.0 };
    let bytes: usize = amounts.iter().map(|(_, bytes)| bytes).sum();
    bytes as f64 / first.elapsed().as_secs_f64().max(1.0)
}
