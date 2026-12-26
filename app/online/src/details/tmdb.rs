//! Films and series from TMDB (https://developer.themoviedb.org), for a viewer who has a key of their own.
//! Its terms: private use, its name shown with a fixed sentence, and answers kept for six months at most.

use serde_json::Value;

use super::fit::plain;
use super::{minutes, number, text, texts, year, Asked, Candidate, Entry, Episode, Source, Trip, Trouble};

const TRIED: usize = 3;

pub async fn check(trip: &Trip<'_>) -> Result<(), Trouble> {
    get(trip, "configuration", &[]).await.map(|_| ())
}

pub async fn entries(trip: &Trip<'_>, asked: &Asked) -> Result<Vec<Entry>, Trouble> {
    let is_series = asked.episodes.is_some();
    let wanted = plain(&asked.title);
    let is_near = |found: &&Value| {
        let named = ["title", "name", "original_title", "original_name"].iter().any(|name| found[name].as_str().is_some_and(|name| plain(name) == wanted));
        let near = asked.year.zip(released(found)).is_none_or(|(asked, year)| if is_series { year <= asked + 1 } else { year.abs_diff(asked) <= 1 });
        named && near
    };
    let mut entries = Vec::new();
    for found in results(trip, &asked.title, is_series).await?.iter().filter(is_near).take(TRIED) {
        let Some(id) = found["id"].as_u64() else { continue };
        entries.push(if is_series { series(trip, id, asked).await? } else { film(trip, id).await? });
    }
    Ok(entries)
}

pub async fn search(trip: &Trip<'_>, words: &str, is_series: bool) -> Result<Vec<Candidate>, Trouble> {
    let kind = if is_series { "series" } else { "film" };
    let candidate = |found: &Value| {
        let kind_name = if is_series { "Series" } else { "Film" };
        Some(Candidate {
            id: format!("tmdb-{kind}-{}", found["id"].as_u64()?),
            title: text(&found["title"]).or_else(|| text(&found["name"]))?,
            note: released(found).map_or_else(|| kind_name.to_owned(), |year| format!("{kind_name}, {year}")),
        })
    };
    Ok(results(trip, words, is_series).await?.iter().filter_map(candidate).take(10).collect())
}

pub async fn film(trip: &Trip<'_>, id: u64) -> Result<Entry, Trouble> {
    let film = get(trip, &format!("movie/{id}"), &[("append_to_response", "credits")]).await?;
    let crew = film["credits"]["crew"].as_array().into_iter().flatten();
    let directors = crew.filter(|one| one["job"] == "Director").filter_map(|one| text(&one["name"])).take(3).collect();
    let minutes = minutes(&film["runtime"]);
    entry(format!("tmdb-film-{id}"), format!("https://www.themoviedb.org/movie/{id}"), &film, minutes, directors, vec![])
}

/// Only the asked season is read. Another one is read when somebody asks for it.
pub async fn series(trip: &Trip<'_>, id: u64, asked: &Asked) -> Result<Entry, Trouble> {
    let season = format!("season/{}", asked.season.unwrap_or(1));
    let series = get(trip, &format!("tv/{id}"), &[("append_to_response", &format!("credits,{season}"))]).await?;
    let episode = |episode: &Value| {
        Some(Episode {
            season: number(&episode["season_number"])?,
            number: number(&episode["episode_number"])?,
            title: text(&episode["name"])?,
            story: text(&episode["overview"]),
            minutes: minutes(&episode["runtime"]),
        })
    };
    let episodes = series[&season]["episodes"].as_array().into_iter().flatten().filter_map(episode).collect();
    let length = minutes(&series["episode_run_time"][0]);
    entry(format!("tmdb-series-{id}"), format!("https://www.themoviedb.org/tv/{id}"), &series, length, vec![], episodes)
}

fn entry(id: String, link: String, found: &Value, minutes: Option<f64>, directors: Vec<String>, episodes: Vec<Episode>) -> Result<Entry, Trouble> {
    Ok(Entry {
        id,
        source: Source::Tmdb,
        link,
        title: text(&found["title"]).or_else(|| text(&found["name"])).ok_or_else(|| Trouble::Unreachable("a film without a name".into()))?,
        names: text(&found["original_title"]).or_else(|| text(&found["original_name"])).into_iter().collect(),
        year: released(found),
        minutes,
        genres: texts(&found["genres"], "name", 3),
        story: text(&found["overview"]),
        directors,
        cast: texts(&found["credits"]["cast"], "name", 6),
        episodes,
    })
}

fn released(found: &Value) -> Option<u32> {
    year(&found["release_date"]).or_else(|| year(&found["first_air_date"]))
}

async fn results(trip: &Trip<'_>, words: &str, is_series: bool) -> Result<Vec<Value>, Trouble> {
    let mut found = get(trip, if is_series { "search/tv" } else { "search/movie" }, &[("query", words)]).await?;
    Ok(match found["results"].take() {
        Value::Array(results) => results,
        _ => vec![],
    })
}

async fn get(trip: &Trip<'_>, what: &str, query: &[(&str, &str)]) -> Result<Value, Trouble> {
    trip.get(Source::Tmdb, &format!("{}/{what}", trip.book.places.tmdb), query).await
}
