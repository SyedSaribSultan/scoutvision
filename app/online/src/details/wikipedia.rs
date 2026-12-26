//! Films from the English Wikipedia, with their facts from Wikidata. No key. The texts are CC BY-SA and ask for a
//! link back, the facts are free.

use std::collections::HashMap;

use serde_json::Value;

use super::fit::beginning;
use super::{text, Asked, Candidate, Entry, Source, Trip, Trouble};

const STORY: usize = 420;
/// Each one costs a good deal to read.
const TRIED: usize = 4;
const MINUTES: &str = "Q7727";
const HOURS: &str = "Q25235";

pub async fn entries(trip: &Trip<'_>, asked: &Asked) -> Result<Vec<Entry>, Trouble> {
    let words = asked.year.map_or_else(|| format!("{} film", asked.title), |year| format!("{} {year} film", asked.title));
    let mut pages = find(trip, &words).await?;
    pages.truncate(TRIED);
    with_facts(trip, pages).await
}

pub async fn search(trip: &Trip<'_>, words: &str) -> Result<Vec<Candidate>, Trouble> {
    let candidate = |page: Value| {
        Some(Candidate {
            id: format!("wikipedia-{}", page["pageid"].as_u64()?),
            title: name_of(&page),
            note: description(&page).to_owned(),
        })
    };
    Ok(find(trip, &format!("{words} film")).await?.into_iter().filter_map(candidate).collect())
}

pub async fn entry(trip: &Trip<'_>, id: u64) -> Result<Entry, Trouble> {
    let pages = ask(trip, &[("pageids", &id.to_string())]).await?;
    with_facts(trip, pages).await?.pop().ok_or_else(|| Trouble::Unreachable("the page is gone".into()))
}

/// The films among what the search finds, the best first.
async fn find(trip: &Trip<'_>, words: &str) -> Result<Vec<Value>, Trouble> {
    let mut pages = ask(trip, &[("generator", "search"), ("gsrsearch", words), ("gsrlimit", "10")]).await?;
    pages.sort_by_key(|page| page["index"].as_u64());
    pages.retain(is_film);
    Ok(pages)
}

async fn ask(trip: &Trip<'_>, about: &[(&str, &str)]) -> Result<Vec<Value>, Trouble> {
    let mut query = vec![
        ("action", "query"), ("format", "json"), ("formatversion", "2"), ("redirects", "1"),
        ("prop", "extracts|pageprops|info"), ("inprop", "url"),
        ("exintro", "1"), ("explaintext", "1"), ("exlimit", "10"), ("ppprop", "wikibase_item|wikibase-shortdesc"),
    ];
    query.extend_from_slice(about);
    let answer = trip.get(Source::Wikipedia, &trip.book.places.wikipedia, &query).await?;
    Ok(answer["query"]["pages"].as_array().cloned().unwrap_or_default())
}

fn description(page: &Value) -> &str {
    page["pageprops"]["wikibase-shortdesc"].as_str().unwrap_or_default()
}

fn is_film(page: &Value) -> bool {
    let words = format!("{} {}", description(page), page["title"].as_str().unwrap_or_default()).to_lowercase();
    let has = |list: &[&str]| words.split(|c: char| !c.is_alphanumeric()).any(|word| list.contains(&word));
    has(&["film", "movie"]) && !has(&["series", "franchise", "soundtrack", "album", "song", "score", "trilogy", "character", "list", "festival", "awards", "actor", "actress", "director"])
}

/// "Dune (2021 film)" is only called that to tell it from the others.
fn name_of(page: &Value) -> String {
    let title = page["title"].as_str().unwrap_or_default();
    title.rsplit_once(" (").filter(|(_, rest)| rest.ends_with("film)")).map_or(title, |(name, _)| name).to_owned()
}

async fn with_facts(trip: &Trip<'_>, pages: Vec<Value>) -> Result<Vec<Entry>, Trouble> {
    let item = |page: &Value| text(&page["pageprops"]["wikibase_item"]);
    let items: Vec<String> = pages.iter().filter_map(item).collect();
    let facts = if items.is_empty() { Value::Null } else { read(trip, &items, "claims|labels|aliases").await? };
    let entry = |page: &Value| {
        let facts = item(page).map_or(&Value::Null, |item| &facts[item]);
        let claims = &facts["claims"];
        let names = ["en", "mul"].iter().flat_map(|language| {
            let aliases = facts["aliases"][language].as_array().into_iter().flatten().filter_map(|alias| text(&alias["value"]));
            text(&facts["labels"][language]["value"]).into_iter().chain(aliases)
        });
        // Ids until the film is chosen. `name_people` turns them into names.
        let ids = |claim, most| values(claims, claim).filter_map(|value| text(&value["id"])).take(most).collect::<Vec<_>>();
        let (seen, only_heard) = (ids("P161", 6), ids("P725", 6));
        Some(Entry {
            id: format!("wikipedia-{}", page["pageid"].as_u64()?),
            source: Source::Wikipedia,
            link: text(&page["fullurl"])?,
            title: name_of(page),
            names: names.collect(),
            year: values(claims, "P577").filter_map(|value| value["time"].as_str()?.get(1..5)?.parse().ok()).min(),
            minutes: values(claims, "P2047").find_map(length),
            genres: ids("P136", 3),
            story: text(&page["extract"]).map(|story| beginning(&story, STORY)),
            directors: ids("P57", 3),
            cast: if seen.is_empty() { only_heard } else { seen },
            episodes: vec![],
        })
    };
    Ok(pages.iter().filter_map(entry).collect())
}

/// What is said about an item, without the statements marked as wrong.
fn values<'a>(claims: &'a Value, claim: &str) -> impl Iterator<Item = &'a Value> {
    let claims = claims[claim].as_array().into_iter().flatten();
    claims.filter(|claim| claim["rank"] != "deprecated").map(|claim| &claim["mainsnak"]["datavalue"]["value"])
}

fn length(value: &Value) -> Option<f64> {
    let amount: f64 = value["amount"].as_str()?.parse().ok()?;
    match value["unit"].as_str()?.rsplit('/').next()? {
        MINUTES => Some(amount),
        HOURS => Some(amount * 60.0),
        _ => None,
    }
    .filter(|minutes| *minutes > 0.0)
}

async fn read(trip: &Trip<'_>, items: &[String], what: &str) -> Result<Value, Trouble> {
    let query = [("action", "wbgetentities"), ("format", "json"), ("formatversion", "2"), ("ids", &items.join("|")), ("props", what), ("languages", "en|mul")];
    // Both belong to Wikimedia, which counts the questions together.
    Ok(trip.get(Source::Wikipedia, &trip.book.places.wikidata, &query).await?["entities"].take())
}

pub async fn name_people(trip: &Trip<'_>, entry: &mut Entry) -> Result<(), Trouble> {
    let mut items: Vec<String> = [&entry.genres, &entry.directors, &entry.cast].into_iter().flatten().cloned().collect();
    items.sort();
    items.dedup();
    if items.is_empty() {
        return Ok(());
    }
    let found = read(trip, &items, "labels").await?;
    let names: HashMap<&String, String> = items
        .iter()
        .filter_map(|item| Some((item, text(&found[item]["labels"]["en"]["value"]).or_else(|| text(&found[item]["labels"]["mul"]["value"]))?)))
        .collect();
    for list in [&mut entry.genres, &mut entry.directors, &mut entry.cast] {
        *list = list.iter().filter_map(|item| names.get(item).cloned()).collect();
    }
    // "science fiction film" beside a film says one word too many.
    for genre in &mut entry.genres {
        let name = genre.trim_end_matches(" film").trim_end_matches(" anime and manga").to_owned();
        *genre = name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect();
    }
    entry.genres.dedup();
    Ok(())
}
