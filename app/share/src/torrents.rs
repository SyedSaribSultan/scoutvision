//! Films from torrents. librqbit does the talking with other people's computers. Only films and their subtitles are
//! fetched, and sending to others stops when everything is here. docs/SHARING.md says why.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use librqbit::api::TorrentIdOrHash;
use librqbit::dht::DhtPersistenceConfig;
use librqbit::limits::LimitsConfig;
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, Api, DhtSessionConfig, ListenerOptions, Magnet, ManagedTorrent, Session, SessionOptions, SessionPersistenceConfig};
use scoutvision_core::{is_sample, named, natural_order, SUBTITLES, VIDEO};
use serde::{Deserialize, Serialize};
use tokio::time::sleep;

use crate::arriving::{self, free_name, FOLDER, SPARE};
use crate::film::{clean_name, Pieces};
use crate::links::{FileView, Trouble};
use crate::serve::Served;
use crate::swarm::Swarm;
use crate::transfer::Stage;
use crate::view::{ArrivingView, Kind, Progress};
use crate::wire::FilmCard;
use crate::{web, Network, Share};

const NOTE: &str = "torrent.json";
/// What others get from here while a torrent comes in, in bytes a second. Without anything in return they send little.
const GIVES: u32 = 1_000_000;
/// No torrent with films has more files than this.
const MOST_FILES: usize = 5000;

pub enum Source {
    Magnet(String),
    File(Vec<u8>),
}

impl From<String> for Source {
    fn from(link: String) -> Self {
        Self::Magnet(link)
    }
}

impl From<Vec<u8>> for Source {
    fn from(bytes: Vec<u8>) -> Self {
        Self::File(bytes)
    }
}

/// What is in a torrent.
pub struct Listing {
    pub id: String,
    name: String,
    /// In the order they are watched.
    pub films: Vec<FileView>,
    /// Their numbers, and where they lie in the torrent.
    pub subtitles: Vec<(usize, PathBuf)>,
    pub others: usize,
    paths: Vec<PathBuf>,
    bytes: Vec<u8>,
    trackers: Vec<String>,
    peers: Vec<std::net::SocketAddr>,
}

impl Listing {
    /// Title and second line. A single film is called what its file is called.
    pub fn names(&self) -> (String, Option<String>) {
        match &self.films[..] {
            [film] => named(&film.name),
            films => (named(&format!("{}.mkv", self.name)).0, Some(format!("{} films", films.len()))),
        }
    }
}

/// A torrent on its way, as it is written down.
#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub film: FilmCard,
    /// Every chosen file: its number, where it lies in the torrent, and where it goes in the library.
    files: Vec<(usize, PathBuf, PathBuf)>,
    /// The one film in it. With several there is nothing to watch before they are in the library.
    single: Option<usize>,
    trackers: Vec<String>,
    pub keep: bool,
    pub paused: bool,
    /// Everything is here, and the viewer has not said yet whether it stays.
    done: bool,
}

pub struct Torrent {
    pub note: Note,
    pub stage: Stage,
    /// None until librqbit has it, and again when everything is here.
    handle: Option<Arc<ManagedTorrent>>,
    /// The whole film, for the player.
    whole: Option<Arc<Swarm>>,
    is_short: bool,
}

pub struct Torrents {
    session: Arc<Session>,
    api: Api,
}

impl Torrents {
    pub async fn stop(&self) {
        self.session.stop().await;
    }

    /// The parts of one file that are here: how much without a gap from its start, whether its end is, and the spans.
    fn parts(&self, handle: &Arc<ManagedTorrent>, file: usize) -> Option<(u64, bool, Vec<(f64, f64)>)> {
        let (pieces, _) = self.api.api_dump_haves(TorrentIdOrHash::Id(handle.id())).ok()?;
        let (start, size, piece) = handle.with_metadata(|m| (m.file_infos[file].offset_in_torrent, m.file_infos[file].len, u64::from(m.info.lengths().default_piece_length()))).ok()?;
        let (first, last) = ((start / piece) as usize, ((start + size - 1) / piece) as usize);
        let within = |byte: u64| byte.clamp(start, start + size) - start;
        let mut spans: Vec<(u64, u64)> = vec![];
        for index in (first..=last).filter(|i| pieces.get(*i).is_some_and(|bit| *bit)) {
            let (from, to) = (within(index as u64 * piece), within((index as u64 + 1) * piece));
            match spans.last_mut().filter(|span| span.1 == from) {
                Some(span) => span.1 = to,
                None => spans.push((from, to)),
            }
        }
        let ahead = spans.first().filter(|span| span.0 == 0).map_or(0, |span| span.1);
        let has_end = spans.last().is_some_and(|span| span.1 == size);
        Some((ahead, has_end, spans.into_iter().map(|(from, to)| (from as f64 / size as f64, to as f64 / size as f64)).collect()))
    }
}

impl Torrent {
    /// How far the film is that can be watched.
    fn progress(&self, torrents: Option<&Torrents>) -> Progress {
        let film = &self.note.film;
        let mut progress = Progress { size: film.size, pace: film.pace(), duration: film.duration, ..Progress::default() };
        if self.whole.is_some() || matches!(self.stage, Stage::InLibrary(_) | Stage::Whole | Stage::Checking) {
            return Progress { have: 1.0, ahead: film.size, has_end: true, spans: vec![(0.0, 1.0)], ..progress };
        }
        let (Some(handle), Some(torrents)) = (&self.handle, torrents) else { return progress };
        let stats = handle.stats();
        // While old files are being checked, this counts what was checked, not what is here.
        if !stats.file_progress.is_empty() {
            let here: u64 = self.note.files.iter().filter_map(|(index, ..)| stats.file_progress.get(*index)).sum();
            progress.have = (here as f64 / film.size as f64).min(1.0);
        }
        if let Some(live) = stats.live {
            progress.speed = live.download_speed.mbps * (1 << 20) as f64;
            progress.people = live.snapshot.peer_stats.live as usize;
        }
        if let Some((ahead, has_end, spans)) = self.note.single.and_then(|file| torrents.parts(handle, file)) {
            (progress.ahead, progress.has_end, progress.spans) = (ahead, has_end, spans);
        }
        progress
    }

    pub fn view(&self, torrents: Option<&Torrents>) -> ArrivingView {
        let progress = self.progress(torrents);
        let is_there = progress.people > 0;
        let can_watch = self.note.single.is_some();
        self.stage.view(Kind::Torrent, &self.note.film, String::new(), self.note.keep, self.note.paused, can_watch, is_there, progress)
    }
}

impl Share {
    /// Starts librqbit, the first time a torrent needs it. It goes on with what it was doing by itself.
    async fn torrents(&self) -> Result<&Torrents> {
        let start = || async {
            let folder = self.0.config.data.join("torrents");
            std::fs::create_dir_all(&folder)?;
            let is_online = matches!(self.0.config.network, Network::Internet);
            let options = SessionOptions {
                dht: is_online.then(|| DhtSessionConfig {
                    persistence: Some(DhtPersistenceConfig { dump_interval: None, config_filename: Some(folder.join("dht.json")) }),
                    ..Default::default()
                }),
                persistence: Some(SessionPersistenceConfig::Json { folder: Some(folder) }),
                fastresume: true,
                // The router stays as it is, and nothing is called out into the home network.
                listen: Some(ListenerOptions::default()),
                disable_local_service_discovery: true,
                ratelimits: LimitsConfig { upload_bps: std::num::NonZeroU32::new(GIVES), download_bps: None },
                ..Default::default()
            };
            let session = Session::new_with_opts(self.0.config.library.join(FOLDER), options).await?;
            anyhow::Ok(Torrents { api: Api::new(session.clone(), None), session })
        };
        self.0.torrents.get_or_try_init(start).await
    }

    pub(crate) fn has_torrent(&self, id: &str) -> bool {
        self.state().torrents.get(id).is_some_and(|torrent| !matches!(torrent.stage, Stage::InLibrary(_)))
    }

    /// Reads what is in a torrent. For a magnet link this waits until somebody who has it answers.
    pub(crate) async fn list_torrent(&self, source: Source) -> Result<Listing, Trouble> {
        let (add, trackers) = match source {
            Source::Magnet(link) => {
                let magnet = Magnet::parse(&link).ok().filter(|magnet| magnet.as_id20().is_some()).ok_or(Trouble::NotALink)?;
                (AddTorrent::from_url(link), magnet.trackers)
            }
            Source::File(bytes) => (AddTorrent::from_bytes(bytes), vec![]),
        };
        let is_magnet = matches!(add, AddTorrent::Url(_));
        let options = AddTorrentOptions { list_only: true, ..Default::default() };
        let answer = self.torrents().await.map_err(|_| Trouble::NoAnswer)?.session.add_torrent(add, Some(options)).await;
        let answer = answer.map_err(|error| {
            eprintln!("the torrent could not be read: {error:#}");
            if is_magnet { Trouble::NoAnswer } else { Trouble::NoVideo }
        })?;
        let AddTorrentResponse::ListOnly(list) = answer else { return Err(Trouble::Already) };
        let files: Vec<(PathBuf, u64, bool)> = list.info.iter_file_details().map(|file| {
            let attrs = file.attrs();
            (file.filename.to_pathbuf(), file.len, !attrs.padding && !attrs.symlink)
        }).collect();
        if files.len() > MOST_FILES {
            return Err(Trouble::NoVideo);
        }
        let name = list.info.name().unwrap_or_default().into_owned();
        Ok(sort(list.info_hash.as_string(), name, &files, list.torrent_bytes.to_vec(), trackers, list.seen_peers))
    }

    pub(crate) async fn take_torrent(&self, listing: Listing, chosen: Vec<usize>, keep: bool) -> Result<()> {
        let films: Vec<&FileView> = listing.films.iter().filter(|film| chosen.contains(&film.index)).collect();
        let Some(first) = films.first() else { bail!("nothing chosen") };
        let single = (films.len() == 1).then_some(first.index);
        let files = homes(&listing, &films);
        let size = files.iter().map(|(_, _, _, size)| size).sum();
        let (title, subtitle) = if single.is_some() { named(&first.name) } else { (listing.names().0, Some(format!("{} films", films.len()))) };
        let file = files[0].2.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let note = Note {
            film: FilmCard { id: listing.id.clone(), title, subtitle, file, size, duration: 0.0 },
            files: files.into_iter().map(|(index, from, to, _)| (index, from, to)).collect(),
            single,
            trackers: listing.trackers,
            keep: keep || single.is_none(),
            paused: false,
            done: false,
        };
        let folder = self.arriving_folder(&listing.id);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("film.torrent"), &listing.bytes)?;
        arriving::write(&folder.join(NOTE), &note)?;
        self.go_on_with(note, listing.peers);
        Ok(())
    }

    /// Torrents that were under way when the app closed.
    pub(crate) fn go_on_with_torrents(&self) {
        let folders = std::fs::read_dir(self.0.config.library.join(FOLDER)).into_iter().flatten().flatten();
        for note in folders.filter_map(|folder| arriving::read::<Note>(&folder.path().join(NOTE))) {
            self.go_on_with(note, vec![]);
        }
    }

    fn go_on_with(&self, note: Note, peers: Vec<std::net::SocketAddr>) {
        let id = note.film.id.clone();
        let torrent = Torrent { note: note.clone(), stage: Stage::Arriving, handle: None, whole: None, is_short: false };
        self.state().torrents.insert(id.clone(), torrent);
        let me = self.clone();
        self.0.runtime.spawn(async move {
            let ended = if note.done { me.show_whole(&id) } else { me.fetch_torrent(&id, note, peers).await };
            if let Err(error) = ended {
                me.set_torrent(&id, |torrent| torrent.stage = Stage::Failed(format!("{error:#}")));
            }
        });
        self.changed();
    }

    fn set_torrent(&self, id: &str, change: impl FnOnce(&mut Torrent)) {
        if let Some(torrent) = self.state().torrents.get_mut(id) {
            change(torrent);
        }
        self.changed();
    }

    async fn fetch_torrent(&self, id: &str, note: Note, peers: Vec<std::net::SocketAddr>) -> Result<()> {
        let folder = self.arriving_folder(id);
        let torrents = self.torrents().await?;
        let options = AddTorrentOptions {
            only_files: Some(note.files.iter().map(|(index, ..)| *index).collect()),
            output_folder: Some(folder.join("files").to_string_lossy().into_owned()),
            overwrite: true,
            paused: note.paused,
            trackers: Some(note.trackers.clone()),
            initial_peers: Some(peers).filter(|peers| !peers.is_empty()),
            ..Default::default()
        };
        let bytes = std::fs::read(folder.join("film.torrent"))?;
        let handle = torrents.session.add_torrent(AddTorrent::from_bytes(bytes), Some(options)).await?.into_handle().ok_or_else(|| anyhow!("the torrent did not start"))?;
        let is_wanted = self.state().torrents.get_mut(id).map(|torrent| torrent.handle = Some(handle.clone())).is_some();
        if !is_wanted {
            // Removed in the meantime.
            return torrents.session.delete(TorrentIdOrHash::Id(handle.id()), true).await;
        }
        let mut brought = vec![];
        loop {
            sleep(Duration::from_millis(300)).await;
            if !self.state().torrents.contains_key(id) {
                return Ok(());
            }
            let stats = handle.stats();
            if let Some(error) = stats.error {
                bail!("{error}");
            }
            self.bring_subtitles(id, &folder, &stats.file_progress, &mut brought)?;
            if stats.finished {
                break;
            }
            if !stats.file_progress.is_empty() {
                let here: u64 = note.files.iter().filter_map(|(index, ..)| stats.file_progress.get(*index)).sum();
                self.see_to_it(id, torrents, &handle, note.film.size.saturating_sub(here)).await;
            }
            self.changed();
        }
        self.set_torrent(id, |torrent| {
            torrent.stage = Stage::Checking;
            torrent.note.done = true;
            self.keep_torrent(&torrent.note);
        });
        // The player goes over to the finished file before the torrent goes away.
        self.show_whole(id)?;
        torrents.session.delete(TorrentIdOrHash::Id(handle.id()), false).await?;
        self.set_torrent(id, |torrent| torrent.handle = None);
        Ok(())
    }

    /// Pauses and goes on, as the viewer and the disk want it.
    async fn see_to_it(&self, id: &str, torrents: &Torrents, handle: &Arc<ManagedTorrent>, missing: u64) {
        let Ok(free) = fs4::available_space(&self.0.config.library) else { return };
        let wants_rest = {
            let mut state = self.state();
            let Some(torrent) = state.torrents.get_mut(id) else { return };
            // With a little more asked for than given up, so that it does not flicker at the border.
            torrent.is_short = free < missing + if torrent.is_short { SPARE } else { SPARE / 2 };
            torrent.stage = if torrent.is_short { Stage::NoSpace { free } } else { Stage::Arriving };
            torrent.is_short || torrent.note.paused
        };
        let changed = match (wants_rest, handle.is_paused()) {
            (true, false) => torrents.session.pause(handle).await,
            (false, true) => torrents.session.unpause(handle).await,
            _ => Ok(()),
        };
        if let Err(error) = changed {
            eprintln!("the torrent did not pause or go on: {error:#}");
        }
    }

    /// Subtitles that are here are put beside the film under its name, so that the player finds them.
    fn bring_subtitles(&self, id: &str, folder: &Path, here: &[u64], brought: &mut Vec<usize>) -> Result<()> {
        let files = self.state().torrents.get(id).filter(|torrent| torrent.note.single.is_some()).map(|torrent| torrent.note.files.clone()).unwrap_or_default();
        for (index, from, to) in files.iter().skip(1).filter(|(index, ..)| here.get(*index).is_some_and(|bytes| *bytes > 0)) {
            let from = folder.join("files").join(from);
            if brought.contains(index) || std::fs::metadata(&from).map_or(true, |file| file.len() != here[*index]) {
                continue;
            }
            std::fs::create_dir_all(folder.join("subtitles"))?;
            std::fs::copy(from, folder.join("subtitles").join(to.file_name().unwrap_or_default()))?;
            brought.push(*index);
        }
        Ok(())
    }

    /// Everything is here.
    fn show_whole(&self, id: &str) -> Result<()> {
        let Some(note) = self.state().torrents.get(id).map(|torrent| torrent.note.clone()) else { return Ok(()) };
        let folder = self.arriving_folder(id);
        if note.single.is_some() {
            let file = std::fs::File::open(folder.join("files").join(&note.files[0].1))?;
            let size = file.metadata()?.len();
            let swarm = Swarm::new(id.to_owned(), Pieces { size, piece: web::PIECE, hashes: vec![] }, file, None, self.0.limit.clone());
            if let Some(address) = self.0.address.get() {
                address.replace(id, Served::Film { swarm: swarm.clone(), pace: note.film.pace() });
            }
            self.set_torrent(id, |torrent| torrent.whole = Some(swarm));
        }
        if note.keep { self.take_in_torrent(id) } else { self.set_torrent(id, |torrent| torrent.stage = Stage::Whole); Ok(()) }
    }

    /// Moves everything into the library. Nothing that is there is ever written over.
    fn take_in_torrent(&self, id: &str) -> Result<()> {
        let Some(note) = self.state().torrents.get(id).map(|torrent| torrent.note.clone()) else { return Ok(()) };
        let folder = self.arriving_folder(id);
        let library = &self.0.config.library;
        // A single film brings its own name. Several share a folder.
        let first = note.files[0].2.components().next().map(|part| PathBuf::from(part.as_os_str())).ok_or_else(|| anyhow!("no name"))?;
        let ending = if note.single.is_some() { first.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default() } else { String::new() };
        let first = first.to_string_lossy();
        let stem = first.strip_suffix(ending.as_str()).unwrap_or(&first).to_owned();
        let new = free_name(library, &stem, &ending);
        for (_, from, to) in &note.files {
            let name = to.to_string_lossy();
            let Some(rest) = name.strip_prefix(stem.as_str()) else { continue };
            let target = library.join(format!("{new}{rest}"));
            let from = folder.join("files").join(from);
            if target.exists() || !from.exists() {
                continue;
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(from, target)?;
        }
        if let Err(error) = std::fs::remove_dir_all(&folder) {
            eprintln!("the torrent's folder stayed behind: {error}");
        }
        let path = library.join(format!("{new}{ending}"));
        self.set_torrent(id, |torrent| torrent.stage = Stage::InLibrary(path));
        Ok(())
    }

    fn keep_torrent(&self, note: &Note) {
        if let Err(error) = arriving::write(&self.arriving_folder(&note.film.id).join(NOTE), note) {
            eprintln!("the torrent's note could not be written: {error}");
        }
    }

    // What the viewer can do with it. All of these say false when there is no such torrent.

    pub(crate) fn pause_torrent(&self, id: &str, paused: bool) -> bool {
        self.change_note(id, |note| note.paused = paused).is_some()
    }

    pub(crate) fn measure_torrent(&self, id: &str, duration: f64) -> bool {
        self.change_note(id, |note| note.film.duration = duration).is_some()
    }

    pub(crate) fn keep_torrent_film(&self, id: &str) -> bool {
        let Some(stage) = self.change_note(id, |note| note.keep = true) else { return false };
        if stage == Stage::Whole {
            if let Err(error) = self.take_in_torrent(id) {
                self.set_torrent(id, |torrent| torrent.stage = Stage::Failed(error.to_string()));
            }
        }
        true
    }

    fn change_note(&self, id: &str, change: impl FnOnce(&mut Note)) -> Option<Stage> {
        let mut state = self.state();
        let torrent = state.torrents.get_mut(id)?;
        change(&mut torrent.note);
        if !matches!(torrent.stage, Stage::InLibrary(_)) {
            self.keep_torrent(&torrent.note);
        }
        Some(torrent.stage.clone())
    }

    /// Lets go of a torrent. Its folder is cleared away by the caller.
    pub(crate) fn drop_torrent(&self, id: &str) -> Option<impl std::future::Future<Output = ()> + Send + 'static> {
        let torrent = self.state().torrents.remove(id)?;
        let me = self.clone();
        Some(async move {
            if let (Some(handle), Some(torrents)) = (torrent.handle, me.0.torrents.get()) {
                let _ = torrents.session.delete(TorrentIdOrHash::Id(handle.id()), true).await;
            }
        })
    }

    /// Where the player reads its film, and what the film is.
    pub(crate) fn torrent_film(&self, id: &str) -> Option<(Served, FilmCard)> {
        let state = self.state();
        let torrent = state.torrents.get(id)?;
        let film = torrent.note.film.clone();
        if let Some(swarm) = &torrent.whole {
            return Some((Served::Film { swarm: swarm.clone(), pace: film.pace() }, film));
        }
        let (handle, file) = (torrent.handle.clone()?, torrent.note.single?);
        let size = handle.with_metadata(|m| m.file_infos[file].len).ok()?;
        Some((Served::Torrent { handle, file, size }, film))
    }
}

/// Sorts the files of a torrent into films, subtitles and the rest, which is never fetched.
fn sort(id: String, name: String, files: &[(PathBuf, u64, bool)], bytes: Vec<u8>, trackers: Vec<String>, peers: Vec<std::net::SocketAddr>) -> Listing {
    let is = |path: &Path, endings: &[&str]| path.extension().is_some_and(|ending| endings.contains(&ending.to_string_lossy().to_ascii_lowercase().as_str()));
    // librqbit refuses paths that lead out of the folder. This keeps them out of the list as well.
    let is_plain = |path: &Path| path.components().all(|part| matches!(part, Component::Normal(_)));
    let good = files.iter().enumerate().filter(|(_, (path, size, is_real))| *is_real && *size > 0 && is_plain(path));
    let mut films: Vec<FileView> = good
        .clone()
        .filter(|(_, (path, ..))| is(path, VIDEO))
        .map(|(index, (path, size, _))| FileView { index, name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(), size: *size, chosen: !is_sample(path) })
        .collect();
    films.sort_by(|a, b| natural_order(&files[a.index].0.to_string_lossy(), &files[b.index].0.to_string_lossy()));
    if films.iter().all(|film| !film.chosen) {
        films.iter_mut().for_each(|film| film.chosen = true);
    }
    let subtitles: Vec<_> = good.filter(|(_, (path, ..))| is(path, SUBTITLES)).map(|(index, (path, ..))| (index, path.clone())).collect();
    let others = files.iter().filter(|(_, _, is_real)| *is_real).count() - films.len() - subtitles.len();
    let paths = files.iter().map(|(path, ..)| path.clone()).collect();
    let sizes_of = |index: usize| files[index].1;
    let subtitles = subtitles.into_iter().filter(|(index, _)| sizes_of(*index) < 64 << 20).collect();
    Listing { id, name, films, subtitles, others, paths, bytes, trackers, peers }
}

/// Where the chosen films and their subtitles go in the library: their number, the place in the torrent, the new
/// place and the size. The first is a film.
fn homes(listing: &Listing, films: &[&FileView]) -> Vec<(usize, PathBuf, PathBuf, u64)> {
    let several = films.len() > 1;
    let shared = several.then(|| clean_name(&listing.name).unwrap_or_else(|| "Films".into()));
    let within = |name: String| shared.as_ref().map_or_else(|| PathBuf::from(&name), |folder| Path::new(folder).join(&name));
    let mut homes: Vec<(usize, PathBuf, PathBuf, u64)> = vec![];
    let mut stems = vec![];
    for (at, film) in films.iter().enumerate() {
        let name = clean_name(&film.name).unwrap_or_else(|| format!("Film {}.mkv", at + 1));
        // Two seasons may use the same names in two folders.
        let is_new = !homes.iter().any(|(_, _, home, _)| home.file_name().is_some_and(|other| other.to_string_lossy() == name));
        let name = if is_new { name } else { format!("{} {name}", at + 1) };
        let stem = |name: &str| name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_owned();
        stems.push((stem(&film.name), stem(&name)));
        homes.push((film.index, listing.paths[film.index].clone(), within(name), film.size));
    }
    for (index, path) in &listing.subtitles {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        // It says which film it belongs to in its own name, or in the folder it lies in.
        let folder = path.parent().and_then(|folder| folder.file_name()).unwrap_or_default().to_string_lossy();
        let own = stems.iter().filter(|(old, _)| file.starts_with(old.as_str())).max_by_key(|(old, _)| old.len());
        let (rest, stem) = match own.or_else(|| stems.iter().find(|(old, _)| *old == folder)) {
            Some((old, new)) => (file.strip_prefix(old.as_str()).filter(|rest| rest.starts_with(|c: char| !c.is_alphanumeric())).map_or_else(|| format!(".{file}"), str::to_owned), new),
            None if !several => (format!(".{file}"), &stems[0].1),
            None => continue,
        };
        if let Some(name) = clean_name(&format!("{stem}{rest}")) {
            homes.push((*index, path.clone(), within(name), 0));
        }
    }
    homes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(name: &str, files: &[&str]) -> Listing {
        let files: Vec<_> = files.iter().map(|path| (PathBuf::from(path), 10, true)).collect();
        sort("x".into(), name.into(), &files, vec![], vec![], vec![])
    }

    fn places(listing: &Listing) -> Vec<String> {
        let films: Vec<&FileView> = listing.films.iter().filter(|film| film.chosen).collect();
        homes(listing, &films).into_iter().map(|(_, _, to, _)| to.to_string_lossy().replace('\\', "/")).collect()
    }

    #[test]
    fn one_film_comes_with_its_subtitles() {
        let list = listing("Salt 2020", &["Salt.2020.mkv", "Subs/English.srt", "Salt.2020.de.srt", "sample/salt-sample.mkv", "RARBG.txt", "setup.exe"]);
        assert_eq!((list.films.len(), list.others), (2, 2));
        assert_eq!(places(&list), ["Salt.2020.mkv", "Salt.2020.English.srt", "Salt.2020.de.srt"]);
        assert_eq!(list.films.iter().filter(|film| film.chosen).count(), 1);
    }

    #[test]
    fn a_season_gets_a_folder() {
        let list = listing("Show S01", &["e10.mkv", "e9.mkv", "Subs/e9/2_English.srt", "e10.en.srt", "loose.srt"]);
        assert_eq!(places(&list), ["Show S01/e9.mkv", "Show S01/e10.mkv", "Show S01/e9.2_English.srt", "Show S01/e10.en.srt"]);
        assert_eq!(list.names().1.as_deref(), Some("2 films"));
    }

    #[test]
    fn nothing_leaves_the_folder() {
        let list = listing("../x", &["../../a.mkv", "b.mkv"]);
        assert_eq!(list.films.len(), 1);
        assert_eq!(places(&list), ["b.mkv"]);
    }
}
