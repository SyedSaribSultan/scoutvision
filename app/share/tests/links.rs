//! Films from links: a small web site and a torrent, both inside this computer.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use librqbit::{create_torrent, spawn_utils::BlockingSpawner, AddTorrent, AddTorrentOptions, CreateTorrentOptions, ListenerOptions, Session, SessionOptions};
use scoutvision_share::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MB: usize = 1 << 20;

fn random(bytes: usize) -> Vec<u8> {
    let mut film = vec![0; bytes];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut film);
    film
}

/// A web site with one film.
struct Site {
    film: Vec<u8>,
    /// Bytes a second over each connection.
    speed: f64,
    has_ranges: bool,
    is_gone: AtomicBool,
    sent: AtomicUsize,
}

impl Site {
    async fn open(film: Vec<u8>, speed: f64, has_ranges: bool) -> (Arc<Self>, String) {
        let site = Arc::new(Self { film, speed, has_ranges, is_gone: AtomicBool::new(false), sent: AtomicUsize::new(0) });
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", door.local_addr().unwrap());
        let me = site.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = door.accept().await {
                let me = me.clone();
                tokio::spawn(async move { me.answer(stream).await });
            }
        });
        (site, address)
    }

    async fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let mut asked = vec![];
        while !asked.ends_with(b"\r\n\r\n") {
            asked.push(stream.read_u8().await?);
        }
        let asked = String::from_utf8_lossy(&asked).to_ascii_lowercase();
        let path = asked.split(' ').nth(1).unwrap_or("");
        let plain = |status: &str, kind: &str, body: &str| format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        if path.starts_with("/page") {
            return stream.write_all(plain("200 OK", "text/html; charset=utf-8", "<html>").as_bytes()).await;
        }
        if path.starts_with("/picture") {
            return stream.write_all(plain("200 OK", "image/png", "png").as_bytes()).await;
        }
        if path.starts_with("/moved") {
            return stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: /real/Moved.Film.2021.mkv\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        }
        if !path.contains(".mkv") || (self.is_gone.load(Relaxed) && !path.contains("fresh")) {
            return stream.write_all(plain("403 Forbidden", "text/html", "no").as_bytes()).await;
        }
        let size = self.film.len();
        let range = asked.lines().find_map(|line| line.strip_prefix("range: bytes=")).filter(|_| self.has_ranges);
        let (from, to) = range.map_or((0, size), |range| {
            let (from, to) = range.trim().split_once('-').unwrap();
            (from.parse().unwrap(), to.parse::<usize>().unwrap() + 1)
        });
        let status = if range.is_some() { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{size}", to - 1) } else { "200 OK".into() };
        stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: video/x-matroska\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", to - from).as_bytes()).await?;
        for part in self.film[from..to].chunks(64 << 10) {
            if self.is_gone.load(Relaxed) && !path.contains("fresh") {
                break;
            }
            stream.write_all(part).await?;
            self.sent.fetch_add(part.len(), Relaxed);
            tokio::time::sleep(Duration::from_secs_f64(part.len() as f64 / self.speed)).await;
        }
        Ok(())
    }
}

fn start(folder: &Path) -> Share {
    let library = folder.join("Movies & TV");
    std::fs::create_dir_all(&library).unwrap();
    Share::start(Config { data: folder.join("data"), library, network: Network::Here(AddressBook::new()), maker: None, upload: None, changed: Arc::new(|| {}) })
}

async fn until<T>(share: &Share, what: &str, seconds: u64, is_so: impl Fn(&View) -> Option<T>) -> T {
    let began = Instant::now();
    loop {
        let view = share.view();
        if let Some(found) = is_so(&view) {
            return found;
        }
        assert!(began.elapsed().as_secs() < seconds, "never happened: {what}\n{view:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn found(share: &Share) -> FoundView {
    until(share, "the link is read", 20, |view| match &view.link {
        Some(LinkView::Found(found)) => Some(found.clone()),
        Some(LinkView::Failed { why }) => panic!("failed: {why:?}"),
        _ => None,
    })
    .await
}

async fn trouble(share: &Share, link: &str) -> Trouble {
    share.look(link);
    until(share, "the link fails", 20, |view| match &view.link {
        Some(LinkView::Failed { why }) => Some(*why),
        _ => None,
    })
    .await
}

fn state(view: &View) -> Option<ArrivingState> {
    view.arriving.first().map(|film| film.state.clone())
}

async fn in_library(share: &Share, seconds: u64) -> PathBuf {
    until(share, "in the library", seconds, |view| match state(view) {
        Some(ArrivingState::InLibrary { path }) => Some(path.into()),
        Some(ArrivingState::Failed { message }) => panic!("failed: {message}"),
        _ => None,
    })
    .await
}

async fn read(address: &str, from: usize, length: usize) -> Vec<u8> {
    let rest = address.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut stream = TcpStream::connect(host).await.unwrap();
    stream.write_all(format!("GET /{path} HTTP/1.1\r\nRange: bytes={from}-{}\r\n\r\n", from + length - 1).as_bytes()).await.unwrap();
    let mut head = vec![];
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.unwrap());
    }
    assert!(head.starts_with(b"HTTP/1.1 206"), "{}", String::from_utf8_lossy(&head));
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).await.unwrap();
    bytes
}

fn is_clean(folder: &Path) -> bool {
    std::fs::read_dir(folder.join("Movies & TV/.arriving")).map_or(true, |mut all| all.next().is_none())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_becomes_a_film_in_the_library() {
    let folder = tempfile::tempdir().unwrap();
    let film = random(30 * MB + 7);
    let (_site, address) = Site::open(film.clone(), 60e6, true).await;
    let share = start(folder.path());
    share.look(&format!("{address}/moved?key=1"));
    let what = found(&share).await;
    assert_eq!((what.title.as_str(), what.subtitle.as_deref(), what.from.as_deref()), ("Moved Film", Some("2021"), Some("127.0.0.1")));
    assert_eq!(what.films[0].size, film.len() as u64);
    assert!(share.view().arriving.is_empty(), "nothing is on its way before the viewer says so");
    share.take_link(&[], true);
    let path = in_library(&share, 20).await;
    assert_eq!(path.file_name().unwrap(), "Moved.Film.2021.mkv");
    assert!(std::fs::read(&path).unwrap() == film);
    assert_eq!(scoutvision_core::identify(&path).unwrap().id, what.id, "the saved position belongs to the same film");
    assert!(is_clean(folder.path()));
}

#[tokio::test(flavor = "multi_thread")]
async fn watching_from_a_link() {
    let folder = tempfile::tempdir().unwrap();
    let film = random(60 * MB);
    let (_site, address) = Site::open(film.clone(), 1.5e6, true).await;
    let share = start(folder.path());
    share.look(&format!("{address}/Film.mkv"));
    let id = found(&share).await.id;
    // The start and the end are read to see what it is, before the viewer decides.
    let place = share.address(&id).await.unwrap();
    assert!(read(&place, 0, MB).await == film[..MB]);
    share.measured(&id, 600.0);
    share.take_link(&[], false);
    let began = Instant::now();
    let at = 40 * MB + 5;
    assert!(read(&place, at, MB).await == film[at..at + MB]);
    assert!(began.elapsed().as_secs_f64() < 4.0, "a jump took {:?}", began.elapsed());
    until(&share, "it can start", 15, |view| view.arriving[0].can_start.then_some(())).await;
    assert!(share.view().arriving[0].have < 0.8);
    until(&share, "whole", 30, |view| (state(view) == Some(ArrivingState::Whole)).then_some(())).await;
    share.remove(&id);
    until(&share, "cleared away", 5, |view| (view.arriving.is_empty() && is_clean(folder.path())).then_some(())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_that_ends_goes_on_with_a_fresh_one() {
    let folder = tempfile::tempdir().unwrap();
    let film = random(40 * MB);
    let (site, address) = Site::open(film.clone(), 4e6, true).await;
    let share = start(folder.path());
    share.look(&format!("{address}/old/Film.mkv"));
    found(&share).await;
    share.take_link(&[], true);
    until(&share, "half", 20, |view| (view.arriving[0].have > 0.5).then_some(())).await;
    // The app closes and comes back.
    share.stop().await;
    drop(share);
    let share = start(folder.path());
    assert!(share.view().arriving[0].have > 0.45);
    site.is_gone.store(true, Relaxed);
    until(&share, "the link ended", 30, |view| (state(view) == Some(ArrivingState::Ended)).then_some(())).await;
    share.look(&format!("{address}/fresh/Film.mkv"));
    let path = in_library(&share, 30).await;
    assert!(std::fs::read(&path).unwrap() == film);
    assert!(share.view().link.is_none());
    let sent = site.sent.load(Relaxed);
    assert!(sent < film.len() + 16 * MB, "{sent} bytes were sent for {}", film.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_only_goes_from_start_to_end() {
    let folder = tempfile::tempdir().unwrap();
    let film = random(8 * MB + 1);
    let (_site, address) = Site::open(film.clone(), 60e6, false).await;
    let share = start(folder.path());
    share.look(&format!("{address}/Film.mkv"));
    found(&share).await;
    share.take_link(&[], true);
    assert!(std::fs::read(in_library(&share, 20).await).unwrap() == film);
}

#[tokio::test(flavor = "multi_thread")]
async fn links_that_lead_nowhere() {
    let folder = tempfile::tempdir().unwrap();
    let (_site, address) = Site::open(random(MB), 60e6, true).await;
    let share = start(folder.path());
    assert_eq!(trouble(&share, "hello").await, Trouble::NotALink);
    assert_eq!(trouble(&share, "magnet:?dn=nothing").await, Trouble::NotALink);
    assert_eq!(trouble(&share, &format!("{address}/page")).await, Trouble::WebPage);
    assert_eq!(trouble(&share, &format!("{address}/picture")).await, Trouble::NoVideo);
    assert_eq!(trouble(&share, &format!("{address}/other")).await, Trouble::Ended);
    assert_eq!(trouble(&share, "http://127.0.0.1:1/Film.mkv").await, Trouble::NoAnswer);
    share.look(&format!("{address}/Film.mkv"));
    found(&share).await;
    share.drop_link();
    until(&share, "nothing stays behind", 5, |view| (view.link.is_none() && is_clean(folder.path())).then_some(())).await;
}

/// Somebody who has a torrent, and the tracker that knows them.
struct Seeder {
    _session: Arc<Session>,
    _folder: tempfile::TempDir,
    magnet: String,
    file: Vec<u8>,
}

async fn seeder(files: &[(&str, &[u8])], speed: u32) -> Seeder {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("Show S01");
    for (name, bytes) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let tracker = format!("http://{}/announce", door.local_addr().unwrap());
    let options = CreateTorrentOptions { piece_length: Some(256 << 10), trackers: vec![tracker.clone()], ..Default::default() };
    let torrent = create_torrent(&root, options, &BlockingSpawner::new(4)).await.unwrap();
    let file = torrent.as_bytes().unwrap().to_vec();
    let session = Session::new_with_opts(
        folder.path().to_owned(),
        SessionOptions {
            dht: None,
            disable_trackers: true,
            disable_local_service_discovery: true,
            listen: Some(ListenerOptions { listen_addr: (std::net::Ipv4Addr::LOCALHOST, 0).into(), ipv4_only: true, ..Default::default() }),
            ratelimits: librqbit::limits::LimitsConfig { upload_bps: std::num::NonZeroU32::new(speed), download_bps: None },
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let options = AddTorrentOptions { overwrite: true, output_folder: Some(root.to_string_lossy().into_owned()), ..Default::default() };
    let handle = session.add_torrent(AddTorrent::from_bytes(file.clone()), Some(options)).await.unwrap().into_handle().unwrap();
    handle.wait_until_completed().await.unwrap();
    let here: SocketAddr = session.listen_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = door.accept().await {
            let mut asked = vec![0; 4096];
            let _ = stream.read(&mut asked).await;
            let mut answer = b"d8:intervali60e5:peers6:".to_vec();
            answer.extend([127, 0, 0, 1]);
            answer.extend(here.port().to_be_bytes());
            answer.push(b'e');
            let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", answer.len()).as_bytes()).await;
            let _ = stream.write_all(&answer).await;
        }
    });
    let hash: String = handle.info_hash().as_string();
    let tracker = tracker.replace(':', "%3A").replace('/', "%2F");
    Seeder { _session: session, _folder: folder, magnet: format!("magnet:?xt=urn:btih:{hash}&dn=Show&tr={tracker}"), file }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_season_from_a_magnet_link() {
    let folder = tempfile::tempdir().unwrap();
    let films = [random(5 * MB), random(6 * MB), random(7 * MB)];
    let seeder = seeder(&[("Show.S01E01.mkv", &films[0]), ("Show.S01E02.mkv", &films[1]), ("Show.S01E03.mkv", &films[2]), ("Subs/Show.S01E02/English.srt", b"hello"), ("read me.txt", b"x")], 50_000_000).await;
    let share = start(folder.path());
    share.look(&seeder.magnet);
    let what = found(&share).await;
    assert_eq!((what.films.len(), what.subtitles, what.others, what.from.as_deref()), (3, 1, 1, None));
    let chosen: Vec<usize> = what.films.iter().filter(|film| !film.name.contains("E01")).map(|film| film.index).collect();
    share.take_link(&chosen, true);
    let path = in_library(&share, 40).await;
    assert_eq!(path, folder.path().join("Movies & TV/Show S01"));
    assert!(std::fs::read(path.join("Show.S01E02.mkv")).unwrap() == films[1]);
    assert!(std::fs::read(path.join("Show.S01E03.mkv")).unwrap() == films[2]);
    assert_eq!(std::fs::read(path.join("Show.S01E02.English.srt")).unwrap(), b"hello");
    assert_eq!(std::fs::read_dir(&path).unwrap().count(), 3, "nothing that was not chosen");
    assert!(is_clean(folder.path()));
    share.look(&seeder.magnet);
    found(&share).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn watching_from_a_torrent() {
    let folder = tempfile::tempdir().unwrap();
    let film = random(40 * MB);
    let seeder = seeder(&[("Film.2020.mkv", &film), ("English.srt", b"hello")], 6_000_000).await;
    let file = folder.path().join("film.torrent");
    std::fs::write(&file, &seeder.file).unwrap();
    let share = start(folder.path());
    share.look_at_file(&file);
    let what = found(&share).await;
    let id = what.id.clone();
    share.take_link(&[what.films[0].index], false);
    until(&share, "it begins", 20, |view| view.arriving.first().is_some_and(|film| film.have > 0.0).then_some(())).await;
    share.measured(&id, 60.0);
    let place = share.address(&id).await.unwrap();
    let began = Instant::now();
    let at = 30 * MB + 5;
    assert!(read(&place, at, MB).await == film[at..at + MB]);
    assert!(began.elapsed().as_secs_f64() < 4.0, "a jump took {:?}", began.elapsed());

    // The app closes and comes back.
    let had = share.view().arriving[0].have;
    share.stop().await;
    drop(share);
    let share = start(folder.path());
    until(&share, "it goes on where it was", 20, |view| view.arriving.first().is_some_and(|film| film.have >= had * 0.8 && film.duration == 60.0).then_some(())).await;

    // One read goes on while the torrent ends and the file takes over.
    let place = share.address(&id).await.unwrap();
    assert!(read(&place, 0, film.len()).await == film);
    until(&share, "whole", 20, |view| (state(view) == Some(ArrivingState::Whole)).then_some(())).await;
    assert!(read(&place, at, MB).await == film[at..at + MB]);
    let beside = share.beside(&id).unwrap();
    assert_eq!(std::fs::read(beside.with_file_name("Film.2020.English.srt")).unwrap(), b"hello");
    share.keep(&id);
    let path = in_library(&share, 5).await;
    assert_eq!(path.file_name().unwrap(), "Film.2020.mkv");
    assert!(path.with_file_name("Film.2020.English.srt").exists() && is_clean(folder.path()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_is_paused_and_removed() {
    let folder = tempfile::tempdir().unwrap();
    let film = random(30 * MB);
    let seeder = seeder(&[("Film.mkv", &film)], 3_000_000).await;
    let share = start(folder.path());
    share.look(&seeder.magnet);
    let what = found(&share).await;
    share.take_link(&[what.films[0].index], true);
    until(&share, "it begins", 20, |view| view.arriving.first().is_some_and(|film| film.have > 0.0).then_some(())).await;
    share.pause(&what.id, true);
    until(&share, "paused", 5, |view| (state(view) == Some(ArrivingState::Paused)).then_some(())).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let had = share.view().arriving[0].have;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(share.view().arriving[0].have, had);
    share.pause(&what.id, false);
    until(&share, "it goes on", 15, |view| (view.arriving[0].have > had).then_some(())).await;
    assert_eq!(trouble(&share, &seeder.magnet).await, Trouble::Already);
    share.remove(&what.id);
    until(&share, "cleared away", 10, |view| (view.arriving.is_empty() && is_clean(folder.path())).then_some(())).await;
}
