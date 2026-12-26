//! Whole evenings between a host and friends, all inside this computer: real links, pretend films.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use scoutvision_share::*;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MB: usize = 1 << 20;

struct Home {
    share: Share,
    folder: TempDir,
}

impl Home {
    fn new(book: &AddressBook, upload: f64) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let share = open(folder.path(), book, upload);
        Self { share, folder }
    }

    fn online() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let share = start(folder.path(), Network::Internet, None);
        Self { share, folder }
    }

    fn library(&self) -> PathBuf {
        self.folder.path().join("Movies & TV")
    }

    fn party(&self) -> PartyView {
        self.share.view().party.expect("a party")
    }

    fn invite(&self) -> String {
        self.party().invite.expect("an invite")
    }

    fn me(&self) -> Option<Person> {
        let party = self.party();
        party.people.into_iter().find(|p| p.id == party.my_id)
    }

    async fn until(&self, what: &str, seconds: u64, is_so: impl Fn(&View) -> bool) {
        let began = Instant::now();
        while !is_so(&self.share.view()) {
            assert!(began.elapsed().as_secs() < seconds, "never happened: {what}\n{:#?}", self.share.view());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Joins, and answers the question about the film. The host says yes.
    async fn come(&self, host: &Home, name: &str, wants: Wants, keep: bool) {
        self.share.join(&host.invite(), name).await.unwrap();
        self.until("the host answers", 10, |v| v.party.as_ref().unwrap().stage == PartyStage::Choosing).await;
        self.share.choose(wants, keep);
        host.until("the friend asks", 10, |v| v.party.as_ref().unwrap().people.iter().any(|p| p.name == name && p.state == PersonState::Asking && p.wants == wants)).await;
        let id = host.party().people.into_iter().find(|p| p.name == name).unwrap().id;
        host.share.admit(&id, true);
        self.until("let in", 10, |v| v.party.as_ref().unwrap().stage == PartyStage::In).await;
    }
}

fn open(folder: &Path, book: &AddressBook, upload: f64) -> Share {
    start(folder, Network::Here(book.clone()), Some(upload))
}

fn start(folder: &Path, network: Network, upload: Option<f64>) -> Share {
    let library = folder.join("Movies & TV");
    std::fs::create_dir_all(&library).unwrap();
    Share::start(Config { data: folder.join("data"), library, network, maker: Some(maker()), upload, changed: Arc::new(|| {}) })
}

/// Built by app/maker/build.sh.
fn maker() -> PathBuf {
    let system = if cfg!(windows) { "windows/ffmpeg.exe" } else if cfg!(target_os = "linux") { "linux/ffmpeg" } else { "mac/ffmpeg" };
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/maker").join(system)
}

/// A pretend film that plays for `seconds`.
fn film(home: &Home, megabytes: usize, seconds: f64) -> (FilmCard, PathBuf, Vec<u8>) {
    let mut bytes = vec![0; megabytes * MB - 12345];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut bytes);
    let path = home.library().join("Salt Country.mkv");
    std::fs::write(&path, &bytes).unwrap();
    let id = blake3::hash(&bytes).to_hex()[..32].to_owned();
    let card = FilmCard { id, title: "Salt Country".into(), subtitle: Some("2021".into()), file: "Salt Country.mkv".into(), size: bytes.len() as u64, duration: seconds };
    (card, path, bytes)
}

async fn hosting(book: &AddressBook, upload: f64, megabytes: usize, seconds: f64) -> (Home, FilmCard, Vec<u8>) {
    let host = Home::new(book, upload);
    let (card, path, bytes) = film(&host, megabytes, seconds);
    let subtitles = vec![Beside { name: "Salt Country.en.srt".into(), bytes: b"hello".to_vec() }];
    host.share.host(card.clone(), path, subtitles, None, "Sarib").await.unwrap();
    host.until("there is an invite", 2, |v| v.party.as_ref().unwrap().invite.is_some()).await;
    (host, card, bytes)
}

fn is_in_library(view: &View) -> bool {
    matches!(view.arriving.first().map(|a| &a.state), Some(ArrivingState::InLibrary { .. }))
}

#[tokio::test(flavor = "multi_thread")]
async fn three_friends_get_the_film() {
    let book = AddressBook::new();
    let (host, _, bytes) = hosting(&book, 10e6, 40, 60.0).await;
    let friends = [Home::new(&book, 10e6), Home::new(&book, 10e6), Home::new(&book, 10e6)];
    let began = Instant::now();
    tokio::join!(
        friends[0].come(&host, "Ali", Wants::Film, true),
        friends[1].come(&host, "Sara", Wants::Film, true),
        friends[2].come(&host, "Omar", Wants::Film, true),
    );
    for friend in &friends {
        friend.until("the film is in the library", 40, is_in_library).await;
        assert_eq!(std::fs::read(friend.library().join("Salt Country.mkv")).unwrap(), bytes);
        assert_eq!(std::fs::read(friend.library().join("Salt Country.en.srt")).unwrap(), b"hello");
        assert!(!friend.library().join(".arriving").read_dir().is_ok_and(|mut left| left.next().is_some()), "nothing is left behind");
    }
    let took = began.elapsed().as_secs_f64();
    println!("40 MB to three friends at 10 MB/s: {took:.1} s. One after the other: 12.6 s");
    assert!(took < 9.0, "friends have to pass pieces on: {took}");
    host.until("everyone has it", 10, |v| v.sending.first().is_some_and(|s| s.state == SendingState::Done)).await;
    // A fourth finds no seat.
    let late = Home::new(&book, 10e6);
    late.share.join(&host.invite(), "Late").await.unwrap();
    late.until("no seat", 10, |v| v.party.as_ref().unwrap().stage == PartyStage::Refused { why: Refusal::Full }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_closes_the_app_and_goes_on() {
    let book = AddressBook::new();
    let (host, card, bytes) = hosting(&book, 5e6, 20, 60.0).await;
    let mut ali = Home::new(&book, 5e6);
    ali.come(&host, "Ali", Wants::Film, true).await;
    ali.until("some of it is here", 20, |v| v.arriving.first().is_some_and(|a| a.have > 0.3)).await;
    ali.share.stop().await;
    let had = ali.share.view().arriving[0].have;
    // The host ends the party too. What was promised still goes out.
    host.share.leave();
    ali.share = open(ali.folder.path(), &book, 5e6);
    let after = ali.share.view().arriving[0].have;
    assert!(after > 0.25 && after >= had - 0.2, "kept {after} of {had}");
    ali.until("the film is in the library", 30, is_in_library).await;
    assert_eq!(std::fs::read(ali.library().join("Salt Country.mkv")).unwrap(), bytes);
    host.until("the host knows", 10, |v| v.sending.iter().any(|s| s.id == card.id && s.state == SendingState::Done)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pausing_removing_and_keeping() {
    let book = AddressBook::new();
    let (host, card, _) = hosting(&book, 6e6, 24, 60.0).await;
    let (ali, sara) = (Home::new(&book, 6e6), Home::new(&book, 6e6));
    tokio::join!(ali.come(&host, "Ali", Wants::Film, false), sara.come(&host, "Sara", Wants::Film, true));
    ali.until("it begins", 10, |v| v.arriving.first().is_some_and(|a| a.have > 0.1)).await;
    ali.share.pause(&card.id, true);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let had = ali.share.view().arriving[0].clone();
    assert_eq!(had.state, ArrivingState::Paused);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(ali.share.view().arriving[0].have, had.have, "nothing comes while paused");
    ali.share.pause(&card.id, false);
    sara.share.remove(&card.id);
    ali.until("whole, and not in the library", 30, |v| v.arriving[0].state == ArrivingState::Whole).await;
    assert!(!ali.library().join("Salt Country.mkv").exists());
    ali.share.keep(&card.id);
    assert!(ali.library().join("Salt Country.mkv").exists());
    sara.until("removed", 5, |v| v.arriving.is_empty()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!sara.library().join(".arriving").join(&card.id).exists(), "the parts are gone");
}

/// Asks the local address as a player does.
async fn ask(address: &str, range: &str) -> (String, Vec<u8>) {
    let rest = address.strip_prefix("http://").unwrap();
    let (server, path) = rest.split_once('/').unwrap();
    let mut stream = tokio::net::TcpStream::connect(server).await.unwrap();
    stream.write_all(format!("GET /{path} HTTP/1.1\r\nHost: x\r\nRange: bytes={range}\r\n\r\n").as_bytes()).await.unwrap();
    let mut all = vec![];
    loop {
        let mut some = vec![0; 1 << 16];
        let read = stream.read(&mut some).await.unwrap();
        all.extend_from_slice(&some[..read]);
        let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&all[..end]).into_owned();
        let length: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().parse().unwrap();
        if all.len() >= end + 4 + length {
            return (head, all[end + 4..].to_vec());
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn watching_while_it_arrives() {
    let book = AddressBook::new();
    // 0.5 MB a second for a minute and more. It comes in ten times as fast.
    let (host, card, bytes) = hosting(&book, 5e6, 40, 80.0).await;
    let ali = Home::new(&book, 5e6);
    ali.come(&host, "Ali", Wants::Watch, false).await;
    ali.until("it can start", 15, |v| v.arriving.first().is_some_and(|a| a.can_start)).await;
    let have = ali.share.view().arriving[0].have;
    assert!(have < 0.7, "long before it is whole: {have}");
    ali.until("the film may be opened", 5, |_| ali.share.film_to_open().is_some_and(|(_, opens)| opens == Opens::Film)).await;
    let address = ali.share.address(&card.id).await.unwrap();
    let (head, start) = ask(&address, "0-99999").await;
    assert!(head.starts_with("HTTP/1.1 206") && start == bytes[..100_000], "{head}");
    // A jump to a part that is not here yet comes before the rest.
    let far = 34 * MB;
    let began = Instant::now();
    let (_, there) = ask(&address, &format!("{far}-{}", far + 200_000)).await;
    assert_eq!(there, bytes[far..far + 200_001]);
    assert!(began.elapsed().as_secs_f64() < 2.0, "the jump took {:?}", began.elapsed());
    let wrong = address.replace(&card.id, &"0".repeat(32));
    assert!(ask(&wrong, "0-1").await.0.contains("404"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_party_stays_in_step() {
    let book = AddressBook::new();
    let (host, _, _) = hosting(&book, 50e6, 8, 7200.0).await;
    let (ali, sara) = (Home::new(&book, 50e6), Home::new(&book, 50e6));
    tokio::join!(ali.come(&host, "Ali", Wants::Nothing, false), sara.come(&host, "Sara", Wants::Nothing, false));
    host.until("both are ready", 10, |v| v.party.as_ref().unwrap().people.iter().all(|p| p.state == PersonState::Ready)).await;
    assert_eq!(ali.share.target(), None);

    ali.share.control(true, 5.0);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(host.share.target(), None, "only the host starts the film");
    host.share.control(true, 100.0);
    ali.until("the countdown", 5, |v| v.party.as_ref().unwrap().starts_in > 1000.0).await;
    assert_eq!(ali.share.target(), Some(Target { playing: false, position: 100.0 }));
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let at = [&host, &ali, &sara].map(|home| home.share.target().unwrap());
    println!("places: {at:?}");
    assert!(at.iter().all(|t| t.playing && (t.position - at[0].position).abs() < 0.05));

    sara.share.control(false, 101.0);
    for home in [&host, &ali, &sara] {
        home.until("everyone pauses, and knows who did it", 5, |v| v.party.as_ref().unwrap().order.by == "Sara" && !v.party.as_ref().unwrap().order.playing).await;
        assert_eq!(home.share.target(), Some(Target { playing: false, position: 101.0 }));
    }
    ali.share.control(true, 101.0);
    host.until("it goes on", 5, |v| v.party.as_ref().unwrap().order.playing).await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Sara's internet is slow. The others wait, but not for ever, and not twice.
    sara.share.dry(true);
    ali.until("waiting for Sara", 5, |v| v.party.as_ref().unwrap().order.waiting.as_deref() == Some(&sara.party().my_id)).await;
    sara.share.dry(false);
    ali.until("on again", 5, |v| v.party.as_ref().unwrap().order.playing).await;

    ali.share.say("  That sky is unreal ");
    for home in [&host, &ali, &sara] {
        home.until("everyone reads it", 5, |v| v.party.as_ref().unwrap().said.iter().any(|s| s.name == "Ali" && s.text == "That sky is unreal")).await;
    }
    ali.share.leave();
    host.until("Ali is gone", 5, |v| v.party.as_ref().unwrap().people.iter().all(|p| p.name != "Ali")).await;
    host.share.leave();
    sara.until("the party is over", 5, |v| v.party.as_ref().unwrap().stage == PartyStage::Ended).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_and_mistakes() {
    let book = AddressBook::new();
    let (host, card, _) = hosting(&book, 50e6, 4, 60.0).await;
    let ali = Home::new(&book, 50e6);
    assert!(ali.share.join("hello", "Ali").await.is_err());
    assert!(host.share.join(&host.invite(), "Me").await.is_err());
    // The host says no.
    ali.share.join(&host.invite(), "Ali").await.unwrap();
    ali.until("the question", 10, |v| v.party.as_ref().unwrap().stage == PartyStage::Choosing).await;
    ali.share.choose(Wants::Film, true);
    host.until("asked", 10, |v| v.party.as_ref().unwrap().people.len() == 2).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(ali.share.view().arriving.is_empty() && host.share.view().sending.is_empty(), "nothing goes out before the yes");
    host.share.admit(&host.party().people[1].id, false);
    ali.until("refused", 5, |v| v.party.as_ref().unwrap().stage == PartyStage::Refused { why: Refusal::No }).await;
    // An old invite does not open a new party.
    let old = host.invite();
    host.share.leave();
    host.share.host(card, host.library().join("Salt Country.mkv"), vec![], None, "Sarib").await.unwrap();
    ali.share.join(&old, "Ali").await.unwrap();
    ali.until("an old invite", 10, |v| v.party.as_ref().unwrap().stage == PartyStage::Refused { why: Refusal::Ended }).await;
    assert!(ali.me().is_none());
}

/// Through the real internet, so only when asked for: cargo test -p scoutvision-share -- --ignored --nocapture
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn friends_find_each_other_at_once() {
    let mut slowest = 0f64;
    for round in 0..6 {
        let (host, friend) = (Home::online(), Home::online());
        let (card, path, _) = film(&host, 1, 60.0);
        host.share.host(card, path, vec![], None, "Sarib").await.unwrap();
        let began = Instant::now();
        host.until("there is an invite", 30, |v| v.party.as_ref().unwrap().invite.is_some()).await;
        let made = began.elapsed().as_secs_f64();
        let began = Instant::now();
        friend.share.join(&host.invite(), "Ali").await.unwrap();
        friend.until("the host answers", 60, |v| v.party.as_ref().unwrap().stage == PartyStage::Choosing).await;
        let took = began.elapsed().as_secs_f64();
        println!("round {round}: the invite took {made:.1} s, joining {took:.1} s");
        slowest = slowest.max(took);
        tokio::join!(host.share.stop(), friend.share.stop());
    }
    assert!(slowest < 8.0, "{slowest}");
}
