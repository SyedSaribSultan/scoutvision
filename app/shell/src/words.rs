//! Subtitles from the web: the bridge between `app/online`, the player and the interface.
//! Nothing goes out unless the viewer asks, and nothing at all while the switch is off.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use scoutvision_core::{Command, Film, SavedSubtitle, SettingsPatch, SubtitleMode, SubtitleSearch, SubtitleSource, SubtitleTrouble as Trouble};
use scoutvision_online::subtitles::{keep, Offer, Sources, Wanted};
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Manager};

use crate::commands::Answer;
use crate::library::open_with_system;
use crate::player::{self, Player};
use crate::log;

pub struct Words {
    /// A folder for each film, named by its id. The viewer's own folders stay as they are.
    kept: PathBuf,
    /// The key OpenSubtitles gave this app. It never appears in the log or in a message to the interface.
    key: PathBuf,
    /// The last answer, so that opening the menu again asks nobody.
    last: Mutex<Option<Last>>,
}

struct Last {
    wanted: Wanted,
    source: SubtitleSource,
    offers: Vec<Offer>,
}

impl Words {
    pub fn new(data: &Path) -> Self {
        Self { kept: data.join("subtitles"), key: data.join("opensubtitles-key.txt"), last: Mutex::new(None) }
    }

    /// Where the files taken for this film lie. The folder may not be there.
    pub fn folder(&self, film: &Film) -> PathBuf {
        // An id made on another computer must not lead anywhere else.
        self.kept.join(film.id.chars().filter(char::is_ascii_alphanumeric).collect::<String>())
    }

    fn sources(&self) -> Sources {
        let key = fs::read_to_string(&self.key).unwrap_or_default().trim().to_owned();
        Sources::new(Some(key).filter(|key| !key.is_empty()))
    }
}

/// The open film and what to look for, or why nobody is asked.
fn ask(app: &AppHandle) -> Answer<Result<(Film, Wanted), Trouble>> {
    let player = app.state::<Player>();
    let film = player.film().ok_or("No film is open.")?;
    let settings = player.store().settings().map_err(|e| e.to_string())?;
    if !settings.online_subtitles {
        return Ok(Err(Trouble::Off));
    }
    let wanted = Wanted::new(&film, &settings.subtitle_languages, !player::is_arriving(&film));
    Ok(Ok((film, wanted)))
}

#[tauri::command]
pub async fn find_subtitles(app: AppHandle) -> Answer<SubtitleSearch> {
    let result = find(&app).await;
    log::line("answer", "find_subtitles", &result);
    result
}

async fn find(app: &AppHandle) -> Answer<SubtitleSearch> {
    let failed = |trouble| SubtitleSearch { found: vec![], source: None, trouble: Some(trouble) };
    let wanted = match ask(app)? {
        Ok((_, wanted)) => wanted,
        Err(trouble) => return Ok(failed(trouble)),
    };
    let words = app.state::<Words>();
    let answer = |last: &Last| SubtitleSearch { found: last.offers.iter().map(|offer| offer.found.clone()).collect(), source: Some(last.source), trouble: None };
    if let Some(last) = words.last.lock().unwrap().as_ref().filter(|last| last.wanted == wanted && !last.offers.is_empty()) {
        return Ok(answer(last));
    }
    let found = words.sources().find(&wanted).await;
    Ok(match found {
        Ok((source, offers)) => {
            let last = Last { wanted, source, offers };
            let answer = answer(&last);
            *words.last.lock().unwrap() = Some(last);
            answer
        }
        Err(trouble) => failed(trouble),
    })
}

/// Takes one of the last answer, puts it on the film, and keeps it for the next time. None when it worked.
#[tauri::command]
pub async fn take_subtitle(app: AppHandle, id: String) -> Answer<Option<Trouble>> {
    let result = take(&app, &id).await;
    log::line("answer", "take_subtitle", &result);
    result
}

async fn take(app: &AppHandle, id: &str) -> Answer<Option<Trouble>> {
    let (film, wanted) = match ask(app)? {
        Ok(asked) => asked,
        Err(trouble) => return Ok(Some(trouble)),
    };
    let words = app.state::<Words>();
    let offer = {
        let last = words.last.lock().unwrap();
        let last = last.as_ref().filter(|last| last.wanted == wanted);
        last.and_then(|last| last.offers.iter().find(|offer| offer.found.id == id)).cloned()
    };
    let offer = offer.ok_or("These subtitles belong to another film.")?;
    let text = match words.sources().take(&offer).await {
        Ok(text) => text,
        Err(trouble) => return Ok(Some(trouble)),
    };
    let folder = words.folder(&film);
    let found = offer.found.clone();
    let file = spawn_blocking(move || keep(&folder, &found, &text)).await.map_err(|e| e.to_string())?;
    let file = file.map_err(|e| format!("The subtitles could not be saved: {e}"))?;

    let player = app.state::<Player>();
    {
        // The same as picking them in the menu. On counts for the next film too.
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let store = player.store();
        store.save_subtitle(&film.id, SavedSubtitle::File(name)).map_err(|e| e.to_string())?;
        let patch = SettingsPatch { subtitles: Some(SubtitleMode::On), ..Default::default() };
        store.set_settings(&patch).map_err(|e| e.to_string())?;
    }
    // Another film may have been opened meanwhile. These wait for theirs.
    if player.film().is_some_and(|now| now.id == film.id) {
        let add = Command::AddSubtitle { path: file.to_string_lossy().into_owned(), language: Some(offer.found.language) };
        player::on_main(app, move |app| player::command(app, add)).await;
    }
    Ok(None)
}

/// Opens the file the key belongs in, made empty the first time.
#[tauri::command]
pub fn open_subtitle_key(app: AppHandle) -> Answer<()> {
    let file = &app.state::<Words>().key;
    if !file.exists() {
        fs::write(file, "").map_err(|e| e.to_string())?;
    }
    open_with_system(&file.to_string_lossy())
}

/// Opens the website the subtitles come from, in the browser.
#[tauri::command]
pub fn open_subtitle_source(source: SubtitleSource) -> Answer<()> {
    open_with_system(match source {
        SubtitleSource::Subvault => "https://www.gestdown.info",
        SubtitleSource::OpenSubtitles => "https://opensubtitles.com",
    })
}
