//! Series from TVmaze (https://www.tvmaze.com/api): no key, CC BY-SA, asks for a link back.

use serde_json::Value;

use super::fit::plain;
use super::{minutes, number, text, texts, year, Asked, Candidate, Entry, Episode, Source, Trip, Trouble};

/// More series than this never share a name in earnest.
const TRIED: usize = 3;

pub async fn entries(trip: &Trip<'_>, asked: &Asked) -> Result<Vec<Entry>, Trouble> {
    let wanted = plain(&asked.title);
    let mut entries = Vec::new();
    for show in shows(trip, &asked.title).await?.iter().filter(|show| plain(show["name"].as_str().unwrap_or("")) == wanted).take(TRIED) {
        if let Some(id) = show["id"].as_u64() {
            entries.push(entry(trip, id).await?);
        }
    }
    Ok(entries)
}

pub async fn search(trip: &Trip<'_>, words: &str) -> Result<Vec<Candidate>, Trouble> {
    let candidate = |show: &Value| {
        let from = text(&show["network"]["name"]).or_else(|| text(&show["webChannel"]["name"]));
        let year = year(&show["premiered"]).map(|year| year.to_string());
        Some(Candidate {
            id: format!("tvmaze-{}", show["id"].as_u64()?),
            title: text(&show["name"])?,
            note: ["Series".to_owned()].into_iter().chain(year).chain(from).collect::<Vec<_>>().join(", "),
        })
    };
    Ok(shows(trip, words).await?.iter().filter_map(candidate).collect())
}

async fn shows(trip: &Trip<'_>, words: &str) -> Result<Vec<Value>, Trouble> {
    let found = trip.get(Source::TVmaze, &format!("{}/search/shows", trip.book.places.tvmaze), &[("q", words)]).await?;
    Ok(found.as_array().into_iter().flatten().map(|found| found["show"].clone()).collect())
}

pub async fn entry(trip: &Trip<'_>, id: u64) -> Result<Entry, Trouble> {
    let address = format!("{}/shows/{id}", trip.book.places.tvmaze);
    let show = trip.get(Source::TVmaze, &address, &[("embed[]", "episodes"), ("embed[]", "cast")]).await?;
    let episode = |episode: &Value| {
        Some(Episode {
            season: number(&episode["season"])?,
            number: number(&episode["number"])?,
            title: text(&episode["name"])?,
            story: text(&episode["summary"]).map(|story| without_tags(&story)),
            minutes: minutes(&episode["runtime"]),
        })
    };
    let people = show["_embedded"]["cast"].as_array().into_iter().flatten();
    Ok(Entry {
        id: format!("tvmaze-{id}"),
        source: Source::TVmaze,
        link: text(&show["url"]).unwrap_or_else(|| format!("https://www.tvmaze.com/shows/{id}")),
        title: text(&show["name"]).ok_or_else(|| Trouble::Unreachable("a series without a name".into()))?,
        names: vec![],
        year: year(&show["premiered"]),
        minutes: minutes(&show["averageRuntime"]),
        genres: texts(&show["genres"], "", 3),
        story: text(&show["summary"]).map(|story| without_tags(&story)),
        directors: vec![],
        cast: people.filter_map(|one| text(&one["person"]["name"])).take(6).collect(),
        episodes: show["_embedded"]["episodes"].as_array().into_iter().flatten().filter_map(episode).collect(),
    })
}

/// TVmaze writes its texts in HTML.
fn without_tags(html: &str) -> String {
    let mut story = String::with_capacity(html.len());
    let mut is_tag = false;
    for letter in html.chars() {
        match letter {
            '<' => is_tag = true,
            '>' if is_tag => {
                is_tag = false;
                story.push(' ');
            }
            _ if !is_tag => story.push(letter),
            _ => {}
        }
    }
    let story = story.replace("&nbsp;", " ").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    let story = story.split_whitespace().collect::<Vec<_>>().join(" ");
    // A tag in the middle of a sentence left a gap before its full stop.
    [" .", " ,", " ;", " :", " !", " ?"].iter().fold(story, |story, gap| story.replace(gap, &gap[1..]))
}
