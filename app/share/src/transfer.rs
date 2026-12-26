//! Films under way: those that arrive here and those that others fetch from here.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use iroh::EndpointId;
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout};

use crate::automatic::{Automatic, Quality};
use crate::arriving::{self, modified, move_in, Arrival, Offer, FOLDER, SPARE};
use crate::film::{arriving_file, clean_name, Pieces};
use crate::serve::Served;
use crate::swarm::Swarm;
use crate::web::{self, Web};
use crate::wire::{self, Beside, FilmCard, DONE, LIST};
use crate::{Share, ID};

pub struct Arriving {
    pub note: Arrival,
    pub swarm: Arc<Swarm>,
    pub stage: Stage,
    pub web: Option<Arc<Web>>,
    /// The viewer wants all of it, not only a look.
    decided: Arc<AtomicBool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Arriving,
    NoSpace { free: u64 },
    Checking,
    /// Whole, and waiting for the viewer to say whether it stays.
    Whole,
    InLibrary(PathBuf),
    /// The site no longer has the film.
    Ended,
    Failed(String),
}

pub struct Sending {
    pub offer: Offer,
    pub swarm: Arc<Swarm>,
}

impl Share {
    pub(crate) fn arriving_folder(&self, id: &str) -> PathBuf {
        self.0.config.library.join(FOLDER).join(id)
    }

    fn offer_note(&self, id: &str) -> PathBuf {
        self.0.config.data.join("offers").join(format!("{id}.json"))
    }

    /// Everything that was under way when the app closed.
    pub(crate) fn go_on(&self) {
        let notes = |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let mut any = false;
        for path in notes(self.0.config.data.join("offers")) {
            let Some(offer) = arriving::read::<Offer>(&path).filter(Offer::is_unchanged) else { continue };
            any |= self.serve(offer).is_ok();
        }
        for folder in notes(self.0.config.library.join(FOLDER)) {
            let Some(note) = arriving::read::<Arrival>(&folder.join("film.json")) else { continue };
            if !note.decided {
                let _ = std::fs::remove_dir_all(folder);
                continue;
            }
            let is_from_friend = note.web.is_none();
            any |= self.receive(note).is_ok() && is_from_friend;
        }
        self.go_on_with_torrents();
        if any {
            // Friends must be able to find this computer again.
            let me = self.clone();
            self.0.runtime.spawn(async move { me.net().await.map(drop) });
        }
    }

    // Going out.

    /// Makes a film ready to be sent: every piece gets its fingerprint. `progress` hears how far that is.
    pub(crate) async fn offer(&self, film: FilmCard, path: PathBuf, progress: impl Fn(f64) -> bool + Send + 'static) -> Result<()> {
        if self.state().sending.get(&film.id).is_some_and(|s| s.offer.path == path && s.offer.is_unchanged()) {
            return Ok(());
        }
        let from = path.clone();
        let read = spawn_blocking(move || {
            let file = std::fs::File::open(from)?;
            let modified = modified(&file.metadata()?);
            anyhow::Ok((Pieces::of(&file, progress)?, modified))
        });
        let (pieces, modified) = read.await??;
        let Some(pieces) = pieces else { bail!("stopped") };
        self.serve(Offer { film, path, modified, pieces, friends: vec![], finished: vec![], paused: false })
    }

    fn serve(&self, offer: Offer) -> Result<()> {
        let file = std::fs::File::open(&offer.path)?;
        let swarm = Swarm::new(offer.film.id.clone(), offer.pieces.clone(), file, None, self.0.limit.clone());
        swarm.allow(offer.friends.iter().copied());
        offer.finished.iter().for_each(|who| swarm.finished(*who));
        swarm.paused.store(offer.paused, Relaxed);
        self.state().sending.insert(offer.film.id.clone(), Sending { offer, swarm });
        Ok(())
    }

    /// From now on this friend may have the film, also after the party.
    pub(crate) fn send_to(&self, id: &str, who: EndpointId, waits_for_it: bool) {
        if let Some(copies) = self.state().copies.get(id) {
            copies.allow(who);
        }
        self.with_offer(id, |sending| {
            sending.swarm.allow([who]);
            sending.swarm.waits_for_it(who, waits_for_it);
            if waits_for_it && !sending.offer.friends.contains(&who) {
                sending.offer.friends.push(who);
            }
        });
    }

    pub(crate) fn friend_has_it(&self, id: &str, who: EndpointId, swarm: &Swarm) {
        swarm.finished(who);
        self.with_offer(id, |sending| {
            if !sending.offer.finished.contains(&who) {
                sending.offer.finished.push(who);
            }
        });
        self.changed();
    }

    /// Changes an offer and writes it down. Once everybody has the film there is nothing left to go on with.
    fn with_offer(&self, id: &str, change: impl FnOnce(&mut Sending)) {
        let mut state = self.state();
        let Some(sending) = state.sending.get_mut(id) else { return };
        change(sending);
        let note = self.offer_note(id);
        let written = if sending.swarm.everyone_has_it() { std::fs::remove_file(note).or_else(gone_is_fine).map_err(Into::into) } else { arriving::write(&note, &sending.offer) };
        if let Err(error) = written {
            eprintln!("the offer could not be written down: {error}");
        }
    }

    /// Where a film lies that goes out from here.
    pub fn path_of(&self, id: &str) -> Option<PathBuf> {
        self.state().sending.get(id).filter(|s| s.offer.is_unchanged()).map(|s| s.offer.path.clone())
    }

    pub fn pause_sending(&self, id: &str, paused: bool) {
        self.with_offer(id, |sending| {
            sending.offer.paused = paused;
            sending.swarm.paused.store(paused, Relaxed);
        });
        self.changed();
    }

    /// Friends who do not have it yet keep what they have.
    pub fn stop_sending(&self, id: &str) {
        if let Some(sending) = self.state().sending.remove(id) {
            sending.swarm.over.store(true, Relaxed);
        }
        self.state().copies.remove(id);
        let _ = std::fs::remove_file(self.offer_note(id));
        self.changed();
    }

    // Coming in.

    /// Asks the owner for the list of pieces and begins.
    pub(crate) async fn fetch(&self, film: FilmCard, subtitles: Vec<Beside>, from: String, owner: EndpointId, keep: bool, watch: bool) -> Result<()> {
        if self.state().arriving.contains_key(&film.id) {
            return Ok(());
        }
        let is_film = film.id.len() == ID && film.id.bytes().all(|b| b.is_ascii_hexdigit());
        let ending = clean_name(&film.file).and_then(|name| name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()));
        if !is_film || !ending.is_some_and(|ending| scoutvision_core::VIDEO.contains(&ending.as_str())) {
            bail!("this is not a film");
        }
        let link = self.reach(owner).await?;
        let (mut to, mut answer) = link.open_bi().await?;
        to.write_all(&[LIST]).await?;
        to.write_all(film.id.as_bytes()).await?;
        to.finish()?;
        let pieces: Pieces = timeout(Duration::from_secs(60), wire::read(&mut answer)).await??;
        if !pieces.is_sound(film.size) {
            bail!("the list of pieces does not fit the film");
        }
        let is_subtitle = |name: &str| name.rsplit_once('.').is_some_and(|(_, ending)| scoutvision_core::SUBTITLES.contains(&ending.to_ascii_lowercase().as_str()));
        let subtitles = subtitles.into_iter().filter(|s| is_subtitle(&s.name)).collect();
        let note = Arrival { film, pieces, subtitles, friends: vec![owner], from, web: None, decided: true, keep, watch, paused: false };
        self.receive_new(note)
    }

    /// Writes a film down and begins with it.
    pub(crate) fn receive_new(&self, note: Arrival) -> Result<()> {
        let folder = self.arriving_folder(&note.film.id);
        std::fs::create_dir_all(folder.join("subtitles"))?;
        for subtitle in &note.subtitles {
            if let Some(name) = clean_name(&subtitle.name) {
                std::fs::write(folder.join("subtitles").join(name), &subtitle.bytes)?;
            }
        }
        arriving::write(&folder.join("film.json"), &note)?;
        self.receive(note)
    }

    fn receive(&self, note: Arrival) -> Result<()> {
        let id = note.film.id.clone();
        let folder = self.arriving_folder(&id);
        let file = arriving_file(&folder.join("film.part"), note.pieces.size)?;
        let swarm = Swarm::new(id.clone(), note.pieces.clone(), file, Some(folder.join("have")), self.0.limit.clone());
        swarm.paused.store(note.paused, Relaxed);
        swarm.allow(note.friends.iter().copied());
        // While lighter copies are watched, the film itself waits until there is room for it.
        swarm.held.store(self.lighter_for(&id).is_some(), Relaxed);
        if note.watch {
            swarm.watch(0, note.film.pace());
        }
        let friends = note.friends.clone();
        let decided = Arc::new(AtomicBool::new(note.decided));
        let web = note.web.as_deref().map(|address| Web::new(web::client()?, address).map(Arc::new)).transpose()?;
        if let Some(web) = web.clone() {
            let (swarm, decided) = (swarm.clone(), decided.clone());
            self.0.runtime.spawn(async move { web.pull(&swarm, &decided).await });
        }
        // What an ended link had fetched is on the disk and in the note beside it.
        if let Some(old) = self.state().arriving.insert(id.clone(), Arriving { note, swarm: swarm.clone(), stage: Stage::Arriving, web, decided }) {
            old.swarm.over.store(true, Relaxed);
        }
        for friend in friends {
            self.link(&id, friend);
        }
        let me = self.clone();
        self.0.runtime.spawn(async move { me.see_through(id, swarm).await });
        Ok(())
    }

    /// Others who have pieces of a film that is arriving here.
    pub(crate) fn friends_with(&self, id: &str, friends: impl IntoIterator<Item = EndpointId>) {
        for friend in friends {
            {
                let mut state = self.state();
                let Some(arriving) = state.arriving.get_mut(id) else { return };
                if arriving.note.friends.contains(&friend) {
                    continue;
                }
                arriving.note.friends.push(friend);
                arriving.swarm.allow([friend]);
                self.keep_note(&arriving.note);
            }
            self.link(id, friend);
        }
    }

    fn keep_note(&self, note: &Arrival) {
        if let Err(error) = arriving::write(&self.arriving_folder(&note.film.id).join("film.json"), note) {
            eprintln!("the film's note could not be written: {error}");
        }
    }

    /// Fetches from one person for as long as the film is not whole, however often the link breaks.
    fn link(&self, id: &str, who: EndpointId) {
        let me = self.clone();
        let key = (id.to_owned(), who);
        {
            let mut state = self.state();
            if !state.links.insert(key.clone()) {
                return;
            }
        }
        self.0.runtime.spawn(async move {
            let mut waits = [1, 2, 4, 8].into_iter();
            loop {
                let Some(swarm) = me.state().arriving.get(&key.0).map(|a| a.swarm.clone()) else { break };
                if swarm.is_whole() || swarm.over.load(Relaxed) {
                    break;
                }
                if let Ok(link) = me.reach(who).await {
                    waits = [1, 2, 4, 8].into_iter();
                    *me.state().live.entry(key.0.clone()).or_default() += 1;
                    me.changed();
                    if swarm.pull(&link).await.is_err() {
                        me.forget(who, &link);
                    }
                    swarm.lost(&who);
                    *me.state().live.entry(key.0.clone()).or_default() -= 1;
                    me.changed();
                }
                // Woken early when the film is whole or gone.
                let wait = Duration::from_secs(waits.next().unwrap_or(15));
                let _ = timeout(wait, async { while !swarm.is_whole() && !swarm.over.load(Relaxed) { sleep(Duration::from_millis(200)).await } }).await;
            }
            me.state().links.remove(&key);
        });
    }

    /// Takes a film from its first piece into the library.
    async fn see_through(&self, id: String, swarm: Arc<Swarm>) {
        let folder = self.arriving_folder(&id);
        loop {
            sleep(Duration::from_millis(300)).await;
            if swarm.over.load(Relaxed) {
                return;
            }
            if !swarm.is_whole() {
                let web = self.state().arriving.get(&id).and_then(|arriving| arriving.web.clone());
                if web.as_ref().is_some_and(|web| web.has_ended()) {
                    return self.set_stage(&id, Stage::Ended);
                }
                if web.is_some_and(|web| web.has_changed()) {
                    return self.set_stage(&id, Stage::Failed("The site has another file there now.".into()));
                }
                self.watch_space(&id, &swarm);
                self.changed();
                continue;
            }
            // A small film may be here before the viewer has decided.
            if self.state().arriving.get(&id).is_some_and(|arriving| !arriving.note.decided) {
                continue;
            }
            self.set_stage(&id, Stage::Checking);
            let checked = swarm.clone();
            match spawn_blocking(move || checked.check_again()).await {
                Ok(Ok(true)) => break,
                Ok(Ok(false)) => {
                    self.set_stage(&id, Stage::Arriving);
                    let friends = swarm.allowed();
                    friends.into_iter().for_each(|friend| self.link(&id, friend));
                }
                Ok(Err(error)) => return self.set_stage(&id, Stage::Failed(error.to_string())),
                Err(error) => return self.set_stage(&id, Stage::Failed(error.to_string())),
            }
        }
        for friend in swarm.allowed() {
            let (me, id) = (self.clone(), id.clone());
            self.0.runtime.spawn(async move { me.say_done(&id, friend).await });
        }
        let keep = self.state().arriving.get(&id).is_some_and(|a| a.note.keep);
        if keep {
            self.take_in(&id, &folder);
        } else {
            self.set_stage(&id, Stage::Whole);
        }
    }

    async fn say_done(&self, id: &str, friend: EndpointId) -> Result<()> {
        // The owner may be away for a moment, and then keeps a line in its list for nothing.
        for _ in 0..5 {
            if let Ok(link) = self.reach(friend).await {
                let (mut to, _) = link.open_bi().await?;
                to.write_all(&[DONE]).await?;
                to.write_all(id.as_bytes()).await?;
                to.finish()?;
                let _ = timeout(Duration::from_secs(5), to.stopped()).await;
                return Ok(());
            }
            sleep(Duration::from_secs(15)).await;
        }
        Err(anyhow!("out of reach"))
    }

    fn take_in(&self, id: &str, folder: &Path) {
        let Some(note) = self.state().arriving.get(id).map(|a| a.note.clone()) else { return };
        let stage = match move_in(&folder.join("film.part"), &self.0.config.library, &note) {
            Ok(path) => {
                let _ = std::fs::remove_dir_all(folder);
                Stage::InLibrary(path)
            }
            Err(error) => Stage::Failed(error.to_string()),
        };
        self.set_stage(id, stage);
    }

    /// Stops asking for more while the disk is too full, and goes on by itself when there is room.
    fn watch_space(&self, id: &str, swarm: &Swarm) {
        let missing = ((1.0 - swarm.have()) * swarm.pieces.size as f64) as u64;
        let Ok(free) = fs4::available_space(&self.0.config.library) else { return };
        let was = self.state().arriving.get(id).map(|a| a.stage.clone());
        // With a little more asked for than given up, so that it does not flicker at the border.
        let short = if matches!(was, Some(Stage::NoSpace { .. })) { free < missing + SPARE } else { free < missing + SPARE / 2 };
        let paused = self.state().arriving.get(id).is_some_and(|a| a.note.paused);
        swarm.paused.store(paused || short, Relaxed);
        if !short {
            swarm.clear_problem();
        }
        let stage = if short { Stage::NoSpace { free } } else { Stage::Arriving };
        if was != Some(stage.clone()) {
            self.set_stage(id, stage);
        }
    }

    fn set_stage(&self, id: &str, stage: Stage) {
        if let Some(arriving) = self.state().arriving.get_mut(id) {
            arriving.stage = stage;
        }
        self.changed();
    }

    // What the viewer can do with a film on its way.

    pub fn pause(&self, id: &str, paused: bool) {
        if self.pause_torrent(id, paused) {
            return self.changed();
        }
        if let Some(arriving) = self.state().arriving.get_mut(id) {
            arriving.note.paused = paused;
            arriving.swarm.paused.store(paused, Relaxed);
            self.keep_note(&arriving.note);
        }
        self.changed();
    }

    /// The viewer wants what the link led to.
    pub(crate) fn decide(&self, id: &str, keep: bool) {
        if let Some(arriving) = self.state().arriving.get_mut(id) {
            arriving.note.decided = true;
            arriving.note.keep = keep;
            arriving.note.watch = !keep;
            arriving.decided.store(true, Relaxed);
            if keep {
                arriving.swarm.stop_watching();
            }
            self.keep_note(&arriving.note);
        }
        self.changed();
    }

    /// Says how long a film from a link is. Nobody knew before its start was here.
    pub fn measured(&self, id: &str, duration: f64) {
        if !self.measure_torrent(id, duration) {
            if let Some(arriving) = self.state().arriving.get_mut(id) {
                arriving.note.film.duration = duration;
                self.keep_note(&arriving.note);
            }
        }
        self.changed();
    }

    /// Into the library when it is whole. At once, if it is whole already.
    pub fn keep(&self, id: &str) {
        if self.keep_torrent_film(id) {
            return self.changed();
        }
        let whole = {
            let mut state = self.state();
            let Some(arriving) = state.arriving.get_mut(id) else { return };
            arriving.note.keep = true;
            self.keep_note(&arriving.note);
            arriving.stage == Stage::Whole
        };
        self.tell_keeping();
        if whole {
            self.take_in(id, &self.arriving_folder(id));
        }
    }

    /// Clears a film away that is still on its way, or was only for tonight. One in the library stays there.
    pub fn remove(&self, id: &str) {
        {
            let mut state = self.state();
            if state.automatic.as_ref().is_some_and(|automatic| automatic.id == id) {
                state.automatic.take().inspect(|automatic| automatic.end());
            }
        }
        if let Some(address) = self.0.address.get() {
            address.close(id);
        }
        let torrent = self.drop_torrent(id);
        // Windows keeps an open file, so the last hand has to let go first.
        match self.state().arriving.remove(id) {
            Some(arriving) => {
                arriving.swarm.over.store(true, Relaxed);
                arriving.swarm.changed.notify_waiters();
            }
            None if torrent.is_none() => return,
            None => {}
        }
        let folder = self.arriving_folder(id);
        let me = self.clone();
        self.0.runtime.spawn(async move {
            if let Some(torrent) = torrent {
                torrent.await;
            }
            for _ in 0..20 {
                if std::fs::remove_dir_all(&folder).or_else(gone_is_fine).is_ok() {
                    break;
                }
                sleep(Duration::from_millis(250)).await;
            }
            me.changed();
        });
        self.changed();
    }

    /// The path the film would have beside its subtitle files. There is no film there.
    pub fn beside(&self, id: &str) -> Option<PathBuf> {
        if let Some(automatic) = self.lighter_for(id) {
            return Some(automatic.folder().join("subtitles").join("film.mkv"));
        }
        let name = {
            let state = self.state();
            let film = state.arriving.get(id).map(|a| &a.note.film).or_else(|| state.torrents.get(id).map(|t| &t.note.film))?;
            clean_name(&film.file)?
        };
        Some(self.arriving_folder(id).join("subtitles").join(name))
    }

    /// The address a player can open, for a film that is still arriving.
    pub async fn address(&self, id: &str) -> Result<String> {
        if let Some(automatic) = self.lighter_for(id) {
            return Ok(self.address_here().await?.of_parts(id, automatic));
        }
        let torrent = self.torrent_film(id);
        let (served, film) = match torrent {
            Some(film) => film,
            None => {
                let state = self.state();
                let arriving = state.arriving.get(id).ok_or_else(|| anyhow!("this film is not on its way"))?;
                let pace = arriving.note.film.pace();
                arriving.swarm.watch(0, pace);
                (Served::Film { swarm: arriving.swarm.clone(), pace }, arriving.note.film.clone())
            }
        };
        let ending = film.file.rsplit('.').next().unwrap_or("mkv").to_ascii_lowercase();
        Ok(self.address_here().await?.of(id, &ending, served))
    }

    /// The lighter copies of this film, if they are what is played.
    fn lighter_for(&self, id: &str) -> Option<Arc<Automatic>> {
        self.state().automatic.clone().filter(|automatic| automatic.id == id && automatic.is_played())
    }

    /// The quality for this film. Returns true when the player has to open it again.
    pub fn set_quality(&self, id: &str, quality: Quality) -> bool {
        let automatic = self.state().automatic.clone().filter(|automatic| automatic.id == id);
        let opens = automatic.is_some_and(|automatic| automatic.choose(quality));
        self.changed();
        opens
    }

    /// Where the player stands in a film that is still arriving.
    pub fn playhead(&self, id: &str, position: f64) {
        if let Some(automatic) = self.state().automatic.as_ref().filter(|automatic| automatic.id == id) {
            automatic.at(position, true);
        }
    }

    /// The player is done with it. From now on the rare pieces come first again.
    pub fn closed(&self, id: &str) {
        if let Some(arriving) = self.state().arriving.get(id) {
            arriving.swarm.stop_watching();
        }
    }
}

fn gone_is_fine(error: std::io::Error) -> std::io::Result<()> {
    if error.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(error) }
}
