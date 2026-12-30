use std::sync::{Arc, Mutex as StdMutex};

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;


/// A pretend source. `answer` gets the path with its query, and gives a status and a body.
async fn serve(answer: impl Fn(&str) -> (u16, Vec<u8>) + Send + Sync + 'static) -> (String, Arc<StdMutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let heard: Arc<StdMutex<Vec<String>>> = Arc::default();
    let (asked, answer) = (heard.clone(), Arc::new(answer));
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (asked, answer) = (asked.clone(), answer.clone());
            tokio::spawn(async move {
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    if stream.read(&mut byte).await.unwrap_or(0) == 0 {
                        return;
                    }
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let (status, body) = answer(head.split(' ').nth(1).unwrap());
                asked.lock().unwrap().push(head);
                let start = format!("HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&[start.as_bytes(), &body].concat()).await;
            });
        }
    });
    (address, heard)
}

fn book(folder: &Path, address: &str) -> Book {
    let place = |name: &str| format!("{address}/{name}");
    let places = Places { wikipedia: place("wikipedia"), wikidata: place("wikidata"), tvmaze: place("tvmaze"), tmdb: place("tmdb") };
    Book::with(folder.join("details"), places)
}

fn film(title: &str, year: Option<u32>, minutes: f64) -> Asked {
    Asked { title: title.into(), year, season: None, episodes: None, seconds: minutes * 60.0 }
}

fn entry(title: &str, year: u32, minutes: f64) -> Entry {
    Entry {
        id: format!("wikipedia-{year}"), source: Source::Wikipedia, link: String::new(), title: title.into(), names: vec![], year: Some(year), minutes: Some(minutes),
        genres: vec![], story: None, directors: vec![], cast: vec![], episodes: vec![],
    }
}

fn chosen(asked: &Asked, entries: Vec<Entry>) -> Option<u32> {
    match fit::choose(asked, entries) {
        fit::Choice::One(entry) => entry.year,
        _ => None,
    }
}

#[test]
fn titles_agree_however_they_are_written() {
    for (a, b) in [("Tide: Part Two", "Tide Part 2"), ("Paper-Man", "paperman"), ("Amélie", "Amelie"), ("The Matrix", "Matrix"), ("Rocky II", "Rocky 2"), ("Mr. & Mrs. Smith", "Mr and Mrs Smith"), ("Schindler's List", "Schindlers List")] {
        assert_eq!(fit::plain(a), fit::plain(b));
    }
    for (a, b) in [("Tide", "Tide: Part Two"), ("Alien", "Aliens"), ("V", "5"), ("The", "A")] {
        assert_ne!(fit::plain(a), fit::plain(b));
    }
}

#[test]
fn only_a_film_whose_title_year_and_length_fit_is_taken() {
    let tides = || vec![entry("Tide", 1984, 137.0), entry("Tide", 2021, 155.0), entry("Tide: Part Two", 2024, 166.0)];
    assert_eq!(chosen(&film("Tide", Some(2021), 155.0), tides()), Some(2021));
    assert_eq!(chosen(&film("Tide", Some(2020), 155.0), tides()), Some(2021), "a festival a year before");
    assert_eq!(chosen(&film("Tide", None, 155.0), tides()), None, "both could be it");
    assert_eq!(chosen(&film("Tide", Some(2021), 3.0), tides()), None, "a trailer");
    assert_eq!(chosen(&film("Tide", Some(2005), 155.0), tides()), None);
    assert_eq!(chosen(&film("Boat", None, 0.0), vec![entry("Boat", 2009, 90.0)]), None, "nothing but the name fits");
    assert_eq!(chosen(&film("Boat", None, 3.0), vec![entry("Boat", 2009, 90.0)]), None, "a home video");
    assert_eq!(chosen(&film("The Fellowship of the Ring", Some(2001), 228.0), vec![entry("The Fellowship of the Ring", 2001, 178.0)]), Some(2001), "the long version");
}

#[test]
fn only_names_of_films_and_series_go_out_by_themselves() {
    let of = |name: &str| Asked::of(Path::new(name), 0.0);
    assert!(of("Salt.Country.2021.2160p.mkv").is_named_like_a_film());
    assert!(of("Northbound.S01E04.mkv").is_named_like_a_film());
    assert!(!of("Our summer by the lake.mov").is_named_like_a_film());
    assert_eq!(of("Northbound.S01E04.mkv").key(), of("northbound s02e01 1080p.mkv").key());
}

#[test]
fn a_story_ends_with_a_whole_sentence() {
    let story = "It was written by J. R. R. Tolkien in 1950. A ring is found. Nobody wants it, and everybody does.";
    assert_eq!(fit::beginning(story, 50), "It was written by J. R. R. Tolkien in 1950.");
    assert_eq!(fit::beginning("Short.\nSecond paragraph.", 50), "Short.");
}

fn wiki(path: &str) -> (u16, Vec<u8>) {
    let snak = |value: Value| json!([{ "rank": "normal", "mainsnak": { "datavalue": { "value": value } } }]);
    let body = if path.starts_with("/wikipedia") {
        let page = |id: u32, index: u32, title: &str, note: &str, item: &str| json!({ "pageid": id, "index": index, "title": title, "fullurl": format!("https://en.wikipedia.org/wiki/{id}"),
            "extract": "Salt Country is a 2021 film. It is long.", "pageprops": { "wikibase_item": item, "wikibase-shortdesc": note } });
        json!({ "query": { "pages": [page(2, 2, "Salt Country (soundtrack)", "2021 soundtrack of the film", "Q2"), page(1, 1, "Salt Country (2021 film)", "2021 film by Marianne Oakenfield", "Q1")] } })
    } else if path.contains("props=labels") {
        json!({ "entities": { "Q10": { "labels": { "mul": { "value": "Marianne Oakenfield" } } }, "Q11": { "labels": { "en": { "value": "adventure film" } } } } })
    } else if path.starts_with("/wikidata") {
        json!({ "entities": { "Q1": { "labels": {}, "claims": {
            "P577": snak(json!({ "time": "+2021-09-03T00:00:00Z" })), "P2047": snak(json!({ "amount": "+166", "unit": "http://www.wikidata.org/entity/Q7727" })),
            "P57": snak(json!({ "id": "Q10" })), "P136": snak(json!({ "id": "Q11" })) } } } })
    } else {
        return (404, vec![]);
    };
    (200, body.to_string().into_bytes())
}

#[tokio::test]
async fn a_film_is_asked_for_once_and_kept() {
    let folder = tempfile::tempdir().unwrap();
    let (address, heard) = serve(wiki).await;
    let path = Path::new("/Users/somebody/Private folder/Salt.Country.2021.2160p.GROUP.mkv");
    let asked = Asked::of(path, 9960.0);
    let first = book(folder.path(), &address);
    assert_eq!(first.known(&asked), Details::Unknown);
    let found = first.look(&asked, None, false).await.unwrap();
    let Details::Found { title, year, genres, directors, story, .. } = &found else { panic!("{found:?}") };
    assert_eq!((title.as_str(), *year, genres[0].as_str(), directors[0].as_str()), ("Salt Country", Some(2021), "Adventure", "Marianne Oakenfield"));
    assert!(story.as_ref().unwrap().starts_with("Salt Country is"));

    let sent = heard.lock().unwrap().join("\n").to_lowercase();
    for private in ["somebody", "private", "group", "2160p", "scout", "9960", "mkv"] {
        assert!(!sent.contains(private), "{private} went out");
    }
    let questions = heard.lock().unwrap().len();
    // After a restart, with the source gone.
    let again = book(folder.path(), "http://127.0.0.1:1");
    assert_eq!(again.look(&asked, None, false).await.unwrap(), found);
    assert_eq!(heard.lock().unwrap().len(), questions);
    // Another film with the same name does not get this one's story.
    assert_eq!(again.known(&Asked { seconds: 1200.0, ..asked }), Details::Unsure);
}

#[tokio::test]
async fn the_viewer_has_the_last_word() {
    let folder = tempfile::tempdir().unwrap();
    let (address, _) = serve(wiki).await;
    let book = book(folder.path(), &address);
    let asked = film("My own name for it", None, 20.0);
    assert_eq!(book.look(&asked, None, false).await.unwrap(), Details::Nothing);
    let films = book.search("Salt Country", false, None).await.unwrap();
    assert_eq!(films, [Candidate { id: "wikipedia-1".into(), title: "Salt Country".into(), note: "2021 film by Marianne Oakenfield".into() }]);
    assert!(book.choose(&asked, "wikipedia-x", None).await.is_err());
    assert!(matches!(book.choose(&asked, &films[0].id, None).await.unwrap(), Details::Found { .. }), "even though the length does not fit");
    book.remove(&asked).unwrap();
    assert_eq!(book.look(&asked, None, false).await.unwrap(), Details::Removed, "it is not looked up again");
}

fn tvmaze(path: &str) -> (u16, Vec<u8>) {
    let show = |id: u32, name: &str, year: &str| json!({ "id": id, "url": format!("https://www.tvmaze.com/shows/{id}"), "name": name, "premiered": format!("{year}-01-01"), "averageRuntime": 60, "genres": ["Drama"], "summary": "<p><b>Shameless</b> &amp; loud.</p>" });
    let with = |mut show: Value, episodes: u32| {
        let list: Vec<_> = (1..=episodes).map(|n| json!({ "season": 1, "number": n, "name": format!("Part {n}"), "runtime": 60, "summary": "<p>What happens.</p>" })).collect();
        show["_embedded"] = json!({ "episodes": list, "cast": [{ "person": { "name": "Ines Varga" } }] });
        show
    };
    let body = match path {
        _ if path.contains("Nowhere") => json!([]),
        _ if path.starts_with("/tvmaze/search") => json!([{ "show": show(150, "Shameless", "2011") }, { "show": show(746, "Shameless", "2004") }, { "show": show(9, "Shameless Lover", "2024") }]),
        _ if path.starts_with("/tvmaze/shows/150") => with(show(150, "Shameless", "2011"), 12),
        _ => with(show(746, "Shameless", "2004"), 7),
    };
    (200, body.to_string().into_bytes())
}

#[tokio::test]
async fn series_of_one_name_are_told_apart_by_their_episodes() {
    let folder = tempfile::tempdir().unwrap();
    let (address, heard) = serve(tvmaze).await;
    let book = book(folder.path(), &address);
    let asked = |name: &str| Asked::of(Path::new(name), 3300.0);
    let details = book.look(&asked("Shameless.S01E12.mkv"), None, false).await.unwrap();
    let Details::Found { year, episode, story, cast, .. } = details else { panic!("{details:?}") };
    assert_eq!((year, episode.as_deref(), story.as_deref(), cast[0].as_str()), (Some(2011), Some("Part 12"), Some("What happens."), "Ines Varga"));
    let questions = heard.lock().unwrap().len();
    assert!(matches!(book.look(&asked("Shameless.S01E02.mkv"), None, false).await.unwrap(), Details::Found { .. }), "the whole series is known now");
    assert_eq!(heard.lock().unwrap().len(), questions);

    assert_eq!(book.look(&asked("Shameless.2020.S01E02.mkv"), None, false).await.unwrap(), Details::Unsure);
    assert_eq!(book.look(&asked("Nowhere.S01E02.mkv"), None, false).await.unwrap(), Details::Nothing);
}

#[tokio::test]
async fn a_busy_source_is_left_alone_and_nothing_wrong_is_kept() {
    let folder = tempfile::tempdir().unwrap();
    let (address, heard) = serve(|_| (429, vec![])).await;
    let busy = book(folder.path(), &address);
    let asked = film("Salt Country", Some(2021), 166.0);
    assert_eq!(busy.look(&asked, None, false).await, Err(Trouble::Busy));
    assert_eq!(busy.look(&asked, None, false).await, Err(Trouble::Busy));
    assert_eq!(heard.lock().unwrap().len(), 1);
    let offline = book(folder.path(), "http://127.0.0.1:1");
    assert!(matches!(offline.look(&asked, None, false).await, Err(Trouble::Unreachable(_))));
    assert_eq!(offline.known(&asked), Details::Unknown);
}

#[tokio::test]
async fn a_key_of_ones_own_asks_tmdb_and_a_dead_one_is_no_loss() {
    let folder = tempfile::tempdir().unwrap();
    let (address, _) = serve(|path| {
        if !path.starts_with("/tmdb") {
            return wiki(path);
        }
        if !path.contains("api_key=good") {
            return (401, b"{}".to_vec());
        }
        let film = json!({ "id": 7, "title": "Salt Country", "release_date": "2021-09-03", "runtime": 166, "overview": "A sea without water.", "genres": [{ "name": "Drama" }],
            "credits": { "cast": [{ "name": "Ines Varga" }], "crew": [{ "job": "Director", "name": "Marianne Oakenfield" }] } });
        (200, if path.contains("search") { json!({ "results": [film] }) } else { film }.to_string().into_bytes())
    })
    .await;
    let book = book(folder.path(), &address);
    assert_eq!((book.takes_key("good").await, book.takes_key("bad").await), (Ok(true), Ok(false)));
    let with_key = book.look(&film("Salt Country", Some(2021), 166.0), Some("good"), false).await.unwrap();
    assert!(matches!(&with_key, Details::Found { source: Source::Tmdb, directors, .. } if directors == &["Marianne Oakenfield"]), "{with_key:?}");
    let without = book.look(&film("Salt Country", Some(2020), 166.0), Some("bad"), false).await.unwrap();
    assert!(matches!(without, Details::Found { source: Source::Wikipedia, .. }), "{without:?}");
}

/// Asks the real sources. Run by hand: cargo test -p scoutvision-online real_ -- --ignored --nocapture
#[tokio::test]
#[ignore = "goes online"]
async fn real_films_and_series_are_found() {
    let folder = tempfile::tempdir().unwrap();
    let book = Book::new(folder.path().join("details"));
    let wanted = [
        ("Night.of.the.Living.Dead.1968.1080p.mkv", 96.0, "Night of the Living Dead", Some(1968)), ("Parasite.2019.1080p.mkv", 132.0, "Parasite", Some(2019)),
        ("Heat.1995.1080p.mkv", 170.0, "Heat", Some(1995)), ("Spirited Away (2001).mkv", 125.0, "Spirited Away", Some(2001)),
        ("Breaking.Bad.S01E01.1080p.mkv", 58.0, "Breaking Bad", Some(2008)), ("Shameless.S01E12.mkv", 52.0, "Shameless", Some(2011)),
    ];
    for (file, minutes, right, right_year) in wanted {
        let asked = Asked::of(Path::new(file), minutes * 60.0);
        let mut details = book.look(&asked, None, false).await;
        while details == Err(Trouble::Busy) {
            tokio::time::sleep(Duration::from_secs(15)).await;
            details = book.look(&asked, None, false).await;
        }
        println!("{file}\n  {details:#?}");
        let Ok(Details::Found { title, year, story, cast, .. }) = details else { panic!("{file} was not found") };
        assert_eq!((title.as_str(), year), (right, right_year));
        assert!(story.is_some() && !cast.is_empty(), "{file} lacks something");
    }
    println!("{:#?}", book.search("The Office", true, None).await);
    let wrong = book.look(&Asked::of(Path::new("Heat.1995.mkv"), 180.0), None, false).await;
    assert_eq!(wrong, Ok(Details::Unsure), "three minutes are not the film");
}
