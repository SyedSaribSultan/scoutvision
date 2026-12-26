//! Automatic quality from end to end inside this computer: a real film, the real maker, real links, held to a fixed upload.
//! Needs app/maker/build.sh mac. Only on a Mac, because its video chip makes the test film.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use scoutvision_share::*;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SECONDS: u32 = 60;

fn tool() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/maker/mac/ffmpeg")
}

struct Home {
    share: Share,
    folder: TempDir,
}

fn home(book: &AddressBook, upload: f64) -> Home {
    let folder = tempfile::tempdir().unwrap();
    let library = folder.path().join("films");
    std::fs::create_dir_all(&library).unwrap();
    let share = Share::start(Config { data: folder.path().join("data"), library, network: Network::Here(book.clone()), maker: Some(tool()), upload: Some(upload), changed: Arc::new(|| {}) });
    Home { share, folder }
}

/// A minute of moving pictures in 720 lines with a tone and with subtitles inside, about 8 Mbps.
fn film(home: &Home) -> (FilmCard, PathBuf, Inside) {
    let path = home.folder.path().join("films/Salt Country.mp4");
    let words = home.folder.path().join("words.srt");
    std::fs::write(&words, "1\n00:00:01,000 --> 00:00:03,000\nIt came from the hill.\n").unwrap();
    let made = std::process::Command::new(tool())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc2=size=1280x720:rate=24:duration={SECONDS}")])
        .args(["-f", "lavfi", "-i", &format!("sine=frequency=440:duration={SECONDS}"), "-i"]).arg(&words)
        .args(["-map", "0", "-map", "1", "-map", "2", "-c:s", "mov_text", "-c:v", "h264_videotoolbox", "-b:v", "8000k", "-g", "48", "-c:a", "aac"]).arg(&path)
        .output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let bytes = std::fs::read(&path).unwrap();
    let id = blake3::hash(&bytes).to_hex()[..32].to_owned();
    let card = FilmCard { id, title: "Salt Country".into(), subtitle: None, file: "Salt Country.mp4".into(), size: bytes.len() as u64, duration: SECONDS as f64 };
    let source = Source { path: path.clone(), sound: 0, width: 1280, is_hdr: false };
    (card, path, Inside { source, words: vec![(0, "eng".into(), false)] })
}

async fn until(home: &Home, what: &str, seconds: u64, is_so: impl Fn(&View) -> bool) -> f64 {
    let began = Instant::now();
    while !is_so(&home.share.view()) {
        assert!(began.elapsed().as_secs() < seconds, "never happened: {what}\n{:#?}", home.share.view());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    began.elapsed().as_secs_f64()
}

async fn come(friend: &Home, host: &Home, name: &str, keep: bool) {
    let invite = host.share.view().party.unwrap().invite.unwrap();
    friend.share.join(&invite, name).await.unwrap();
    until(friend, "the host answers", 10, |v| v.party.as_ref().unwrap().stage == PartyStage::Choosing).await;
    friend.share.choose(Wants::Watch, keep);
    until(host, "asked", 10, |v| v.party.as_ref().unwrap().people.iter().any(|p| p.name == name && p.state == PersonState::Asking)).await;
    let id = host.share.view().party.unwrap().people.into_iter().find(|p| p.name == name).unwrap().id;
    host.share.admit(&id, true);
}

async fn hosting(book: &AddressBook, upload: f64) -> (Home, FilmCard) {
    let host = home(book, upload);
    let (card, path, inside) = film(&host);
    host.share.host(card.clone(), path, vec![Beside { name: "Salt Country.ur.srt".into(), bytes: b"beside".to_vec() }], Some(inside), "Sarib").await.unwrap();
    until(&host, "an invite", 5, |v| v.party.as_ref().unwrap().invite.is_some()).await;
    (host, card)
}

/// Asks the local address as a player does.
async fn get(address: &str) -> Vec<u8> {
    let (server, path) = address.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let mut stream = tokio::net::TcpStream::connect(server).await.unwrap();
    stream.write_all(format!("GET /{path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
    let mut all = vec![];
    loop {
        let mut some = vec![0; 1 << 16];
        let read = stream.read(&mut some).await.unwrap();
        assert!(read > 0, "the address closed");
        all.extend_from_slice(&some[..read]);
        let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&all[..end]).into_owned();
        assert!(head.starts_with("HTTP/1.1 200"), "{address}: {head}");
        let length: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().parse().unwrap();
        if all.len() >= end + 4 + length {
            return all[end + 4..].to_vec();
        }
    }
}

/// Held while a jump is timed. The other evenings make copies too, and would slow it down.
static QUIET: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn after_the_jump() {
    // The tests begin together, and the timed one has to take it first.
    tokio::time::sleep(Duration::from_millis(500)).await;
    drop(QUIET.lock().await);
}

/// Writes the whole film as the player would get it, and lets ffmpeg read it. Returns its words, if it has any.
async fn play_through(address: &str, folder: &Path) -> String {
    let place = address.rsplit_once('/').unwrap().0.to_owned();
    let list = String::from_utf8(get(address).await).unwrap();
    let parts = list.matches("#EXTINF").count();
    let mut whole = vec![];
    for part in 0..parts {
        whole.extend(get(&format!("{place}/{part}.mp4")).await);
        whole.extend(get(&format!("{place}/{part}.m4s")).await);
    }
    let path = folder.join("got.mp4");
    std::fs::write(&path, &whole).unwrap();
    let read = std::process::Command::new(tool()).args(["-hide_banner", "-loglevel", "warning", "-i"]).arg(&path).args(["-map", "0:a", "-f", "null", "-"]).output().unwrap();
    format!("{parts} parts, {} KB. {}", whole.len() / 1000, String::from_utf8_lossy(&read.stderr))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_weak_line_gets_a_lighter_film() {
    let quiet = QUIET.lock().await;
    let book = AddressBook::new();
    // 1.2 Mbps out, for a film of 8 Mbps.
    let (host, card) = hosting(&book, 150_000.0).await;
    let ali = home(&book, 150_000.0);
    come(&ali, &host, "Ali", false).await;
    let took = until(&ali, "it can start", 30, |v| v.quality.as_ref().is_some_and(|q| q.can_start)).await;
    until(&ali, "the film may be opened", 5, |_| ali.share.film_to_open().is_some_and(|(_, opens)| opens == Opens::Lighter)).await;
    println!("can start after {took:.1} s");
    assert!(took < 8.0, "{took}");
    let address = ali.share.address(&card.id).await.unwrap();
    let place = address.rsplit_once('/').unwrap().0.to_owned();

    // A jump over most of the film, at once.
    let began = Instant::now();
    let part = get(&format!("{place}/12.m4s")).await;
    println!("a jump of 48 s took {:.1} s, {} KB", began.elapsed().as_secs_f64(), part.len() / 1000);
    assert!(began.elapsed().as_secs_f64() < 7.0, "{:?}", began.elapsed());
    drop(quiet);
    let got = play_through(&address, ali.folder.path()).await;
    println!("{got}");
    assert!(got.starts_with("15 parts") && !got.contains("Invalid") && !got.contains("rror"), "{got}");
    let quality = ali.share.view().quality.unwrap();
    println!("{quality:?}");
    assert!(quality.spans.len() == 1 && quality.spans[0].1 > 0.99, "{:?}", quality.spans);

    // Subtitles from beside the film and from inside it.
    let folder = ali.share.beside(&card.id).unwrap().parent().unwrap().to_owned();
    let mut words: Vec<_> = folder.read_dir().unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    words.sort();
    assert_eq!(words, ["film.0.eng.srt", "film.0.ur.srt"]);
    assert!(std::fs::read_to_string(folder.join("film.0.eng.srt")).unwrap().contains("from the hill"));
    // The host is needed while somebody watches, and is not told to wait for a film nobody wants to keep.
    assert!(matches!(host.share.view().sending[0].state, SendingState::Needed { seconds_left: None }));
    host.share.stop().await;
    assert!(!host.folder.path().join("data/lighter").read_dir().is_ok_and(|mut left| left.next().is_some()), "the parts are cleared away");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_good_line_gets_the_film_itself() {
    after_the_jump().await;
    let book = AddressBook::new();
    let (host, card) = hosting(&book, 12e6).await;
    let ali = home(&book, 12e6);
    come(&ali, &host, "Ali", false).await;
    let took = until(&ali, "the film itself", 20, |v| v.quality.as_ref().is_some_and(|q| q.is_full)).await;
    println!("the film itself after {took:.1} s");
    assert_eq!(ali.share.film_to_open().unwrap().1, Opens::Film);
    assert!(ali.share.address(&card.id).await.unwrap().ends_with(".mp4"));
    // The line breaks down in the middle. The lighter copies take over by themselves.
    ali.share.dry(true);
    assert_eq!(ali.share.film_to_open().unwrap().1, Opens::Lighter);
    // And by hand.
    assert!(ali.share.set_quality(&card.id, Quality::Full));
    assert_eq!(ali.share.film_to_open().map(|(_, opens)| opens), Some(Opens::Film));
    assert!(ali.share.set_quality(&card.id, Quality::SaveData));
    until(&ali, "never above 480", 20, |v| v.quality.as_ref().is_some_and(|q| q.lines.is_some_and(|lines| lines <= 480))).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn friends_pass_parts_on() {
    after_the_jump().await;
    let book = AddressBook::new();
    let (host, card) = hosting(&book, 250_000.0).await;
    let friends = [home(&book, 250_000.0), home(&book, 250_000.0)];
    tokio::join!(come(&friends[0], &host, "Ali", false), come(&friends[1], &host, "Sara", false));
    for friend in &friends {
        until(friend, "it can start", 30, |v| v.quality.as_ref().is_some_and(|q| q.can_start)).await;
    }
    let mut got = vec![];
    for friend in &friends {
        until(friend, "a minute is here", 60, |v| v.quality.as_ref().is_some_and(|q| q.spans.len() == 1 && q.spans[0].1 > 0.99)).await;
        got.push(play_through(&friend.share.address(&card.id).await.unwrap(), friend.folder.path()).await);
    }
    println!("{got:?}. Passed on: {}", host.share.passed_on(&card.id));
    assert!(host.share.passed_on(&card.id) >= 3);
}
