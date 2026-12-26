//! The friend's side of automatic quality. The app, not the player, fetches the parts and picks the quality of each.
//! The player asks this computer for part 12 and gets the best version of it that has arrived.
//! The rules were tried out on bad lines first: docs/SHARING.md, 4a.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use iroh::endpoint::{Connection, SendStream};
use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

use crate::lighter::{parts, Answer, Shelf};
use crate::wire::{self, Beside, FilmCard, Lighter, LIGHT, PART, WORDS};
use crate::{Share, ID};

/// Seconds in hand before the film starts.
pub const START_WITH: f64 = 8.0;
/// A dropped connection shorter than this is never seen.
const IN_HAND: f64 = 120.0;
/// With less than this in hand the host itself is asked. A friend may be slow, or gone.
const SAFE: f64 = 15.0;
/// The line carries the film itself, and this much more.
const EASILY: f64 = 1.75;
/// "Save data" never goes above this.
const SAVING: u32 = 480;

const NOTHING: u8 = 0;
const HERE: u8 = 1;
const ELSEWHERE: u8 = 2;

/// What the viewer chose in the quality menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    #[default]
    Automatic,
    Full,
    SaveData,
}

pub struct Automatic {
    pub id: String,
    pub lighter: Lighter,
    host: EndpointId,
    parts: u32,
    /// Bytes a second of the film itself.
    full_pace: f64,
    shelf: Arc<Shelf>,
    now: Mutex<Now>,
    news: Notify,
    over: AtomicBool,
}

struct Now {
    quality: Quality,
    /// In automatic quality the film itself is played, because the line carries it easily.
    plays_full: bool,
    /// The film has started, so what is played does not change any more without need.
    started: bool,
    have: Vec<Option<u8>>,
    /// The player has these already, so a better version would come too late.
    given: HashSet<u32>,
    /// A part the player waits for.
    asked: Option<u32>,
    playhead: f64,
    /// Bytes a second, and after how many parts that is known.
    speed: f64,
    seen: u32,
    /// Bytes a second each quality really takes, learnt from the parts that came.
    rates: Vec<f64>,
    /// Friends who may be asked, and who may ask.
    friends: HashSet<EndpointId>,
}

impl Automatic {
    pub fn new(id: String, lighter: Lighter, host: EndpointId, size: u64, duration: f64, folder: PathBuf) -> Result<Arc<Self>> {
        let parts = parts(duration);
        let now = Now {
            quality: Quality::Automatic,
            plays_full: false,
            started: false,
            have: vec![None; parts as usize],
            given: HashSet::new(),
            asked: None,
            playhead: 0.0,
            speed: 0.0,
            seen: 0,
            // Most scenes need about half of what a quality may take.
            rates: lighter.iter().map(|rung| rung.kilobits as f64 * 125.0 * 0.6).collect(),
            friends: HashSet::new(),
        };
        Ok(Arc::new(Self { id, lighter, host, parts, full_pace: size as f64 / duration.max(1.0), shelf: Arc::new(Shelf::new(folder)?), now: Mutex::new(now), news: Notify::new(), over: AtomicBool::new(false) }))
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap()
    }

    pub fn folder(&self) -> &std::path::Path {
        self.shelf.folder()
    }

    pub fn quality(&self) -> Quality {
        self.now().quality
    }

    /// Returns true when the player has to open something else.
    pub fn choose(&self, quality: Quality) -> bool {
        let before = self.is_played();
        let mut now = self.now();
        now.quality = quality;
        if quality != Quality::Full {
            now.plays_full = false;
        }
        if quality == Quality::SaveData {
            // Heavier parts that are waiting stay: they are paid for.
            now.speed = now.speed.max(1.0);
        }
        drop(now);
        self.news.notify_waiters();
        before != self.is_played()
    }

    /// The lighter copies are what is played, and not the film itself.
    pub fn is_played(&self) -> bool {
        let now = self.now();
        now.quality != Quality::Full && !now.plays_full
    }

    /// The line may carry the film itself. Only worth finding out before the film starts.
    pub fn tries_full(&self) -> bool {
        let now = self.now();
        now.quality == Quality::Automatic && !now.started && now.seen >= 3 && now.speed > EASILY * self.full_pace
    }

    pub fn play_full(&self, full: bool) {
        self.now().plays_full = full;
    }

    /// The film's own pieces wait while the lighter copies need the line. Without `keep` nobody needs them.
    pub fn leaves_room(&self, keep: bool) -> bool {
        !self.is_played() || self.tries_full() || keep && (self.ahead() > IN_HAND / 2.0 || self.ahead_reaches_the_end())
    }

    /// Where the film is, and whether it has started.
    pub fn at(&self, position: f64, started: bool) {
        let mut now = self.now();
        now.playhead = position.clamp(0.0, (self.parts - 1) as f64 * PART);
        now.started |= started;
    }

    pub fn meet(&self, friends: impl IntoIterator<Item = EndpointId>) {
        self.now().friends.extend(friends);
    }

    pub fn knows(&self, who: &EndpointId) -> bool {
        self.now().friends.contains(who)
    }

    /// Seconds in hand from the playhead on, without a gap.
    pub fn ahead(&self) -> f64 {
        self.now().ahead()
    }

    fn ahead_reaches_the_end(&self) -> bool {
        let now = self.now();
        now.playhead + now.ahead() >= self.parts as f64 * PART - 0.01
    }

    pub fn can_start(&self) -> bool {
        self.ahead() >= START_WITH || self.ahead_reaches_the_end()
    }

    /// The lines of what is shown now. None before the first part.
    pub fn shows(&self) -> Option<u32> {
        let now = self.now();
        now.have[now.part()].map(|rung| self.lighter[rung as usize].lines)
    }

    /// 0 to 1, and what is here as fractions of the film.
    pub fn have(&self) -> (f64, Vec<(f64, f64)>) {
        let now = self.now();
        let count = now.have.len() as f64;
        let mut spans: Vec<(f64, f64)> = vec![];
        for index in (0..now.have.len()).filter(|at| now.have[*at].is_some()) {
            let (from, to) = (index as f64 / count, (index + 1) as f64 / count);
            match spans.last_mut().filter(|last| last.1 >= from - 1e-9) {
                Some(last) => last.1 = to,
                None => spans.push((from, to)),
            }
        }
        (now.have.iter().flatten().count() as f64 / count, spans)
    }

    pub fn end(&self) {
        self.over.store(true, Relaxed);
        self.news.notify_waiters();
    }

    // For the player.

    /// Every part names its own opening, because its quality is only known when it arrives.
    pub fn list(&self) -> String {
        let mut list = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{PART}\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n");
        for part in 0..self.parts {
            list += &format!("#EXT-X-MAP:URI=\"{part}.mp4\"\n#EXTINF:{PART:.1},\n{part}.m4s\n");
        }
        list + "#EXT-X-ENDLIST\n"
    }

    /// The opening of a part, or what comes after it. Waits until the part is here.
    pub async fn read(&self, part: u32, is_opening: bool) -> Result<Vec<u8>> {
        if part >= self.parts {
            bail!("no such part");
        }
        let rung = loop {
            let news = self.news.notified();
            if self.over.load(Relaxed) {
                bail!("the film is gone");
            }
            {
                let mut now = self.now();
                if let Some(rung) = now.have[part as usize] {
                    now.given.insert(part);
                    if now.asked == Some(part) {
                        now.asked = None;
                    }
                    break rung;
                }
                now.asked = Some(part);
            }
            let _ = timeout(Duration::from_millis(500), news).await;
        };
        let bytes = self.shelf.get(rung, part).await?;
        let opening = opening(&bytes)?;
        Ok(if is_opening { bytes[4..opening].to_vec() } else { bytes[opening..].to_vec() })
    }

    // For friends.

    /// A part that is here, or will be in a moment.
    pub async fn part(&self, rung: u8, index: u32) -> Answer {
        for _ in 0..16 {
            let news = self.news.notified();
            if self.shelf.hash(rung, index).is_some() {
                return self.shelf.get(rung, index).await.map_or(Answer::Nothing, |bytes| Answer::Part(rung, bytes));
            }
            let _ = timeout(Duration::from_millis(500), news).await;
        }
        Answer::Nothing
    }

    // Fetching.

    /// Which part to fetch now, and in which quality. None while there is nothing to do.
    fn next(&self) -> Option<(u32, u8)> {
        let now = self.now();
        if now.quality == Quality::Full || now.plays_full {
            return None;
        }
        let best = self.lighter.iter().rposition(|rung| now.quality != Quality::SaveData || rung.lines <= SAVING).unwrap_or(0);
        let (from, ahead) = (now.part(), now.ahead());
        let choose = |ahead: f64| now.choose(ahead).min(best) as u8;
        // The player stands before a gap somewhere else: a jump the playhead does not show yet.
        if let Some(asked) = now.asked.filter(|asked| now.have[*asked as usize].is_none()) {
            return Some((asked, now.choose(0.0).min(best) as u8));
        }
        let enough = if now.quality == Quality::Automatic && !now.started && now.seen >= 3 && now.speed > EASILY * self.full_pace { START_WITH * 2.0 } else { IN_HAND };
        if let Some(missing) = (from..now.have.len()).find(|at| now.have[*at].is_none()) {
            if missing as f64 * PART - now.playhead < enough {
                return Some((missing as u32, choose(ahead)));
            }
        }
        if enough < IN_HAND || ahead < 24.0 && from + 6 < now.have.len() {
            return None;
        }
        // Everything near is here. Weak parts not yet watched are fetched again, better.
        (from..now.have.len()).take_while(|at| *at as f64 * PART < now.playhead + ahead).filter(|at| *at as f64 * PART > now.playhead + 8.0 && !now.given.contains(&(*at as u32)))
            .find_map(|at| now.have[at].filter(|old| choose(30.0) > *old).map(|_| (at as u32, choose(30.0))))
    }
}

impl Now {
    fn part(&self) -> usize {
        ((self.playhead + 0.01) / PART) as usize
    }

    fn ahead(&self) -> f64 {
        let from = self.part();
        let gap = (from..self.have.len()).find(|at| self.have[*at].is_none()).unwrap_or(self.have.len());
        (gap as f64 * PART - self.playhead).max(0.0)
    }

    /// The heaviest quality that arrives well in time. The less in hand, the more careful.
    fn choose(&self, ahead: f64) -> usize {
        let share = if ahead < 8.0 { 0.4 } else if ahead < 20.0 { 0.65 } else { 0.85 };
        self.rates.iter().rposition(|rate| *rate <= self.speed * share).unwrap_or(0)
    }

    fn came(&mut self, rung: u8, index: u32, bytes: f64, seconds: f64) {
        self.have[index as usize] = Some(rung);
        self.seen += 1;
        let measured = bytes / seconds.max(0.005);
        // Believed at once when it is bad news, and slowly when it is good.
        self.speed = match self.speed {
            0.0 => measured,
            speed if measured < speed => measured.max(speed * 0.6 + measured * 0.4),
            speed => speed * 0.6 + measured * 0.4,
        };
        let rate = &mut self.rates[rung as usize];
        *rate = *rate * 0.7 + bytes / PART * 0.3;
    }
}

fn opening(bytes: &[u8]) -> Result<usize> {
    let length = u32::from_le_bytes(bytes.get(..4).ok_or_else(|| anyhow!("a part is broken"))?.try_into()?) as usize + 4;
    if length > bytes.len() { bail!("a part is broken") }
    Ok(length)
}

/// Writes the answer to a friend who asked for a part.
pub async fn answer(to: &mut SendStream, answer: Answer, limit: &crate::limit::Limit) -> Result<()> {
    match answer {
        Answer::Nothing => to.write_all(&[NOTHING]).await?,
        Answer::Elsewhere(rung, who, hash) => {
            to.write_all(&[ELSEWHERE, rung]).await?;
            to.write_all(who.as_bytes()).await?;
            to.write_all(hash.as_bytes()).await?;
        }
        Answer::Part(rung, bytes) => {
            to.write_all(&[HERE, rung]).await?;
            to.write_all(&(bytes.len() as u32).to_le_bytes()).await?;
            for some in bytes.chunks(16 << 10) {
                limit.wait_urgent(some.len()).await;
                to.write_all(some).await?;
            }
        }
    }
    to.finish()?;
    Ok(())
}

enum Came {
    Part { rung: u8, bytes: Vec<u8>, seconds: f64 },
    Elsewhere(u8, EndpointId, blake3::Hash),
    Nothing,
    /// The line got worse on the way.
    TooSlow,
}

impl Share {
    /// Somebody watches while the film arrives, and the host can make lighter copies.
    pub(crate) fn watch_automatically(&self, film: &FilmCard, lighter: Lighter, host: EndpointId) -> Result<Arc<Automatic>> {
        if let Some(known) = self.state().automatic.clone().filter(|known| known.id == film.id) {
            return Ok(known);
        }
        let folder = self.0.config.data.join("lighter").join(format!("{}-here", film.id));
        let automatic = Automatic::new(film.id.clone(), lighter, host, film.size, film.duration, folder)?;
        automatic.meet([host]);
        if let Some(old) = self.state().automatic.replace(automatic.clone()) {
            old.end();
        }
        let (me, parts) = (self.clone(), automatic.clone());
        self.0.runtime.spawn(async move { me.fetch_parts(parts).await });
        let (me, steered) = (self.clone(), automatic.clone());
        self.0.runtime.spawn(async move { me.steer(steered).await });
        Ok(automatic)
    }

    /// Shares the line between the lighter copies and the film itself, and says when the film itself can be played.
    async fn steer(&self, automatic: Arc<Automatic>) {
        while !automatic.over.load(Relaxed) {
            if let Some(target) = self.target() {
                automatic.at(target.position, target.playing);
            }
            if let Some(film) = self.state().arriving.get(&automatic.id) {
                film.swarm.held.store(!automatic.leaves_room(film.note.keep), Relaxed);
                if automatic.is_played() && automatic.tries_full() && film.can_start() {
                    automatic.play_full(true);
                }
            }
            sleep(Duration::from_millis(250)).await;
        }
    }

    /// The text subtitles inside the film, from the host.
    pub(crate) async fn fetch_words(&self, automatic: &Automatic) -> Result<Vec<Beside>> {
        let link = self.reach(automatic.host).await?;
        let (mut to, mut from) = link.open_bi().await?;
        to.write_all(&[WORDS]).await?;
        to.write_all(automatic.id.as_bytes()).await?;
        to.finish()?;
        timeout(Duration::from_secs(600), wire::read(&mut from)).await?
    }

    /// Fetches parts for as long as the lighter copies are wanted.
    pub(crate) async fn fetch_parts(&self, automatic: Arc<Automatic>) {
        let mut waits = [1, 1, 2, 4].into_iter();
        while !automatic.over.load(Relaxed) {
            let Some((index, rung)) = automatic.next() else {
                let _ = timeout(Duration::from_millis(200), automatic.news.notified()).await;
                continue;
            };
            match self.fetch_part(&automatic, index, rung).await {
                Ok(true) => waits = [1, 1, 2, 4].into_iter(),
                Ok(false) => sleep(Duration::from_millis(300)).await,
                Err(error) => {
                    eprintln!("part {index} did not come: {error:#}");
                    sleep(Duration::from_secs(waits.next().unwrap_or(5))).await;
                }
            }
            self.changed();
        }
    }

    async fn fetch_part(&self, automatic: &Arc<Automatic>, index: u32, rung: u8) -> Result<bool> {
        let hurry = automatic.ahead() < SAFE;
        let mut came = self.ask(automatic, automatic.host, index, rung, hurry).await?;
        if let Came::Elsewhere(rung, friend, hash) = came {
            came = match self.ask(automatic, friend, index, rung, true).await {
                Ok(Came::Part { rung, bytes, seconds }) if blake3::hash(&bytes) == hash => Came::Part { rung, bytes, seconds },
                // Too slow, gone or broken. The host has it for certain.
                _ => self.ask(automatic, automatic.host, index, rung, true).await?,
            };
        }
        if matches!(came, Came::TooSlow) {
            came = self.ask(automatic, automatic.host, index, 0, true).await?;
        }
        let Came::Part { rung, bytes, seconds } = came else { return Ok(false) };
        opening(&bytes)?;
        let size = bytes.len() as f64;
        automatic.shelf.put(rung, index, bytes).await?;
        {
            let mut now = automatic.now();
            // The player may have taken the old version meanwhile. Then that one stays.
            if now.given.contains(&index) {
                now.seen += 1;
            } else {
                now.came(rung, index, size, seconds);
            }
        }
        automatic.news.notify_waiters();
        Ok(true)
    }

    async fn ask(&self, automatic: &Automatic, who: EndpointId, index: u32, rung: u8, only_you: bool) -> Result<Came> {
        let link = self.reach(who).await?;
        let asked = self.ask_over(&link, automatic, index, rung, only_you).await;
        if asked.is_err() {
            self.forget(who, &link);
        }
        asked
    }

    async fn ask_over(&self, link: &Connection, automatic: &Automatic, index: u32, rung: u8, only_you: bool) -> Result<Came> {
        let (mut to, mut from) = link.open_bi().await?;
        to.write_all(&[LIGHT]).await?;
        to.write_all(automatic.id.as_bytes()).await?;
        to.write_all(&[rung, only_you as u8]).await?;
        to.write_all(&index.to_le_bytes()).await?;
        to.finish()?;
        let mut kind = [0; 1];
        timeout(Duration::from_secs(25), from.read_exact(&mut kind)).await??;
        if kind[0] == NOTHING {
            return Ok(Came::Nothing);
        }
        let mut given = [0; 1];
        from.read_exact(&mut given).await?;
        let given = given[0];
        if given as usize >= automatic.lighter.len() {
            bail!("a quality that does not exist");
        }
        if kind[0] == ELSEWHERE {
            let (mut who, mut hash) = ([0; 32], [0; 32]);
            from.read_exact(&mut who).await?;
            from.read_exact(&mut hash).await?;
            let who = EndpointId::from_bytes(&who)?;
            return Ok(if automatic.knows(&who) { Came::Elsewhere(given, who, hash.into()) } else { Came::Nothing });
        }
        let mut size = [0; 4];
        from.read_exact(&mut size).await?;
        let size = u32::from_le_bytes(size) as usize;
        if size > 64 << 20 {
            bail!("a part is too large");
        }
        let began = Instant::now();
        let mut bytes = Vec::with_capacity(size);
        while bytes.len() < size {
            // Woken now and then even if nothing comes, to look at the clock.
            if let Ok(chunk) = timeout(Duration::from_millis(250), from.read_chunk(64 << 10)).await {
                bytes.extend_from_slice(&chunk?.ok_or_else(|| anyhow!("a part ended too soon"))?);
            }
            let passed = began.elapsed().as_secs_f64();
            if passed > 60.0 {
                bail!("the part takes too long");
            }
            if given == 0 || passed < 0.7 {
                continue;
            }
            // Begin again with the lightest one, if that saves the picture.
            let left = (size - bytes.len()) as f64;
            let now = automatic.now();
            let until_needed = index as f64 * PART - now.playhead - 1.0;
            if now.started && left / (bytes.len() as f64 / passed).max(1.0) > until_needed.max(1.0) && now.rates[0] * PART < left {
                drop(now);
                let _ = from.stop(0u32.into());
                automatic.now().speed = bytes.len() as f64 / passed;
                return Ok(Came::TooSlow);
            }
        }
        // The first bytes are often here before the clock starts, so a small part would look too quick.
        Ok(Came::Part { rung: given, seconds: began.elapsed().as_secs_f64().max(0.1), bytes })
    }

    /// A friend asks for a part of a lighter copy.
    pub(crate) async fn give_part(&self, who: EndpointId, mut to: SendStream, mut from: iroh::endpoint::RecvStream) -> Result<()> {
        let mut id = [0; ID];
        from.read_exact(&mut id).await?;
        let id = std::str::from_utf8(&id)?.to_owned();
        let mut asked = [0; 6];
        from.read_exact(&mut asked).await?;
        let (rung, only_you, index) = (asked[0], asked[1] == 1, u32::from_le_bytes(asked[2..].try_into()?));
        let (copies, mine) = {
            let state = self.state();
            let copies = state.copies.get(&id).filter(|copies| copies.allows(&who)).cloned();
            (copies, state.automatic.clone().filter(|mine| mine.id == id && mine.knows(&who)))
        };
        // Before the pieces of a whole film, also on the same link.
        to.set_priority(1)?;
        let found = match (copies, mine) {
            (Some(copies), _) => copies.part(who, rung, index, only_you).await,
            (None, Some(mine)) => mine.part(rung, index).await,
            (None, None) => Answer::Nothing,
        };
        answer(&mut to, found, &self.0.limit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maker::ladder;

    fn automatic(folder: &tempfile::TempDir) -> Arc<Automatic> {
        let host = iroh::SecretKey::generate().public();
        Automatic::new("x".into(), ladder(3840, 50_000.0), host, 45_000_000_000, 7200.0, folder.path().join("parts")).unwrap()
    }

    #[test]
    fn it_begins_light_and_climbs_with_what_is_in_hand() {
        let folder = tempfile::tempdir().unwrap();
        let film = automatic(&folder);
        assert_eq!(film.next(), Some((0, 0)));
        // 2 MB a second: enough for 1080 even when careful.
        film.now().came(0, 0, 60_000.0, 0.03);
        assert_eq!(film.next(), Some((1, 4)));
        // 0.15 MB a second: 480 while there is little in hand, more later.
        film.now().speed = 150_000.0;
        assert_eq!(film.next(), Some((1, 1)));
        for part in 1..10 {
            film.now().have[part] = Some(1);
        }
        assert_eq!(film.next(), Some((10, 2)));
        assert_eq!(film.ahead(), 40.0);
        assert!(film.can_start());
    }

    #[test]
    fn a_jump_comes_first_and_save_data_stays_low() {
        let folder = tempfile::tempdir().unwrap();
        let film = automatic(&folder);
        film.now().speed = 9e6;
        film.now().have[0] = Some(0);
        film.now().asked = Some(700);
        assert_eq!(film.next(), Some((700, 4)));
        film.choose(Quality::SaveData);
        assert_eq!(film.next(), Some((700, 2)));
        film.now().asked = None;
        film.at(1200.0, true);
        assert_eq!(film.next(), Some((300, 2)));
        assert!(film.choose(Quality::Full), "the player opens the film itself");
        assert_eq!(film.next(), None);
    }

    #[test]
    fn weak_parts_are_fetched_again_but_not_those_the_player_has() {
        let folder = tempfile::tempdir().unwrap();
        let film = automatic(&folder);
        {
            let mut now = film.now();
            now.started = true;
            now.speed = 5e6;
            for part in 0..31 {
                now.have[part] = Some(if part < 6 { 0 } else { 4 });
            }
            now.given.extend([0, 1, 2, 3]);
        }
        assert_eq!(film.next(), Some((4, 4)));
        film.now().given.extend([4, 5]);
        assert_eq!(film.next(), None);
    }
}
