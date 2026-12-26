//! Remembers films and settings in one small SQLite file.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::{params, Connection, ErrorCode, OptionalExtension};

use crate::library::cover_key;
use crate::{Error, ExternalSubtitle, Film, LibraryFilm, LibraryFolder, LibraryPlace, LibraryPlaceState, Missing, Place, RecentFilm, Result, Settings, SettingsPatch, View};

const VERSION: i64 = 4;
const SCHEMA: &str = "
    CREATE TABLE films (
        id TEXT PRIMARY KEY,
        path TEXT NOT NULL,
        title TEXT NOT NULL,
        subtitle TEXT,
        position REAL NOT NULL DEFAULT 0,
        duration REAL NOT NULL DEFAULT 0,
        watched_at TEXT NOT NULL,
        audio_id INTEGER,
        subtitle_choice TEXT,
        audio_delay REAL NOT NULL DEFAULT 0,
        subtitle_delay REAL NOT NULL DEFAULT 0
    );
    CREATE INDEX films_by_time ON films (watched_at);
    CREATE TABLE settings (name TEXT PRIMARY KEY, value TEXT NOT NULL);
";
/// What the library learned from reading a file: its film, its length, and whether a cover was tried.
const COVERS: &str = "
    CREATE TABLE covers (key TEXT PRIMARY KEY, film_id TEXT NOT NULL, duration REAL NOT NULL);
";
/// Every time a film was watched. The name is kept here too, because the film itself can be forgotten.
/// A film taken off the recent list stays known: its place and its choices are worth keeping.
const HISTORY: &str = "
    CREATE TABLE views (
        id INTEGER PRIMARY KEY,
        film_id TEXT NOT NULL,
        path TEXT NOT NULL,
        title TEXT NOT NULL,
        subtitle TEXT,
        started_at TEXT NOT NULL,
        seen REAL NOT NULL DEFAULT 0,
        finished INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX views_by_film ON views (film_id);
    ALTER TABLE films ADD COLUMN is_off_list INTEGER NOT NULL DEFAULT 0;
";
/// Folders the viewer added to the library. `seen` is what was in it the last time, for when its drive is away.
const PLACES: &str = "
    CREATE TABLE places (path TEXT PRIMARY KEY, seen TEXT);
";
/// ISO 8601 in UTC, so that text order is time order.
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
const RECENT: usize = 24;
/// Less than this, in seconds, was only a look.
const A_VIEW: f64 = 60.0;
const HISTORY_SHOWN: i64 = 500;

/// A subtitle choice made by hand. Off is a choice too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedSubtitle {
    Off,
    /// A track inside the film.
    Track(i64),
    /// A file beside the film, by its name. Its id only counts files, so it changes with them.
    File(String),
}

impl SavedSubtitle {
    /// What to save when the viewer picks `id`. `beside` is what `subtitles_beside` gave for this film.
    pub fn picked(id: Option<i64>, beside: &[ExternalSubtitle]) -> SavedSubtitle {
        let Some(id) = id else {
            return SavedSubtitle::Off;
        };
        match beside.iter().find(|file| file.id == id) {
            Some(file) => SavedSubtitle::File(file.name()),
            None => SavedSubtitle::Track(id),
        }
    }
}

/// What is remembered about one film. The default is a film never seen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Saved {
    /// The last place, as saved. Pass it through `resume_position` before opening.
    pub position: f64,
    pub duration: f64,
    pub audio_id: Option<i64>,
    pub subtitle: Option<SavedSubtitle>,
    pub audio_delay: f64,
    pub subtitle_delay: f64,
}

/// Where a film should start, given where it was left. 0 means from the beginning.
///
/// | Length | Too early to count | Finished when this much is left |
/// |---|---|---|
/// | over 60 minutes | first 60 seconds | 5 % |
/// | 50 to 60 minutes | first 60 seconds | 3 minutes |
/// | 20 to 50 minutes | first 60 seconds | 6 %: 72 seconds of 20 minutes, 2.4 minutes of 40 |
/// | under 20 minutes | first 5 % | 6 % |
pub fn resume_position(position: f64, duration: f64) -> f64 {
    let is_known = duration > 0.0;
    let early = if is_known { (duration * 0.05).min(60.0) } else { 60.0 };
    let credits = (duration * 0.05).max((duration * 0.06).min(180.0));
    if position < early || is_known && duration - position <= credits {
        return 0.0;
    }
    (position - 3.0).max(0.0)
}

/// Whether a film was left so near its end that it counts as watched.
fn is_finished(position: f64, duration: f64) -> bool {
    duration > 0.0 && position > duration / 2.0 && resume_position(position, duration) == 0.0
}

/// The small database of places, choices and settings, with the folder of stills beside it.
pub struct Store {
    db: Connection,
    stills: PathBuf,
    covers: PathBuf,
}

impl Store {
    /// Opens or creates the database. A damaged file is set aside under a new name, never deleted.
    pub fn open(path: impl AsRef<Path>) -> Result<Store> {
        let path = path.as_ref();
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        match Self::connect(path) {
            Err(Error::Store(e)) if is_damage(&e) => {
                set_aside(path)?;
                Self::connect(path)
            }
            result => result,
        }
    }

    fn connect(path: &Path) -> Result<Store> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        let health: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
        if health != "ok" {
            let damage = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT);
            return Err(rusqlite::Error::SqliteFailure(damage, Some(health)).into());
        }

        // Later versions add their steps here, each from the version before it.
        let change = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = change.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > VERSION {
            return Err(Error::NewerStore);
        }
        if version == 0 {
            change.execute_batch(SCHEMA)?;
        }
        if version < 2 {
            change.execute_batch(COVERS)?;
        }
        if version < 3 {
            change.execute_batch(HISTORY)?;
        }
        if version < 4 {
            change.execute_batch(PLACES)?;
        }
        change.pragma_update(None, "user_version", VERSION)?;
        change.commit()?;
        Ok(Store { db, stills: path.with_file_name("stills"), covers: path.with_file_name("covers") })
    }

    /// Everything remembered about a film.
    pub fn saved(&self, id: &str) -> Result<Saved> {
        let sql = "SELECT position, duration, audio_id, subtitle_choice, audio_delay, subtitle_delay
                   FROM films WHERE id = ?1";
        let saved = self.db.query_row(sql, [id], |row| {
            let subtitle: Option<String> = row.get(3)?;
            Ok(Saved {
                position: row.get(0)?,
                duration: row.get(1)?,
                audio_id: row.get(2)?,
                // A file name always has an ending, so it is never "off" or a number.
                subtitle: subtitle.map(|choice| match choice.parse() {
                    Ok(id) => SavedSubtitle::Track(id),
                    Err(_) if choice == "off" => SavedSubtitle::Off,
                    Err(_) => SavedSubtitle::File(choice),
                }),
                audio_delay: row.get(4)?,
                subtitle_delay: row.get(5)?,
            })
        });
        Ok(saved.optional()?.unwrap_or_default())
    }

    /// Puts a film at the top of the recent list. Call it when a film has opened, before saving
    /// anything else about it. A film that was moved or renamed gets its new path here.
    pub fn opened(&self, film: &Film) -> Result<()> {
        let sql = format!(
            "INSERT INTO films (id, path, title, subtitle, watched_at) VALUES (?1, ?2, ?3, ?4, {NOW})
             ON CONFLICT (id) DO UPDATE SET path = excluded.path, title = excluded.title,
                 subtitle = excluded.subtitle, watched_at = excluded.watched_at, is_off_list = 0"
        );
        self.db.execute(&sql, params![film.id, film.path, film.title, film.subtitle])?;
        self.drop_old_stills()
    }

    /// Like every `save_` function, it does nothing for a film that was forgotten, so forgetting
    /// holds while the film still plays. A duration of 0 keeps the one already known.
    pub fn save_position(&self, id: &str, position: f64, duration: f64) -> Result<()> {
        let sql = format!(
            "UPDATE films SET position = ?2, duration = iif(?3 > 0, ?3, duration), watched_at = {NOW}
             WHERE id = ?1"
        );
        self.db.execute(&sql, params![id, position, duration])?;
        Ok(())
    }

    pub fn save_audio(&self, id: &str, audio_id: i64) -> Result<()> {
        self.db.execute("UPDATE films SET audio_id = ?2 WHERE id = ?1", params![id, audio_id])?;
        Ok(())
    }

    /// Make the choice with `SavedSubtitle::picked`.
    pub fn save_subtitle(&self, id: &str, choice: SavedSubtitle) -> Result<()> {
        let choice = match choice {
            SavedSubtitle::Off => "off".to_owned(),
            SavedSubtitle::Track(track) => track.to_string(),
            SavedSubtitle::File(name) => name,
        };
        self.db.execute("UPDATE films SET subtitle_choice = ?2 WHERE id = ?1", params![id, choice])?;
        Ok(())
    }

    pub fn save_delays(&self, id: &str, audio: f64, subtitles: f64) -> Result<()> {
        let sql = "UPDATE films SET audio_delay = ?2, subtitle_delay = ?3 WHERE id = ?1";
        self.db.execute(sql, params![id, audio, subtitles])?;
        Ok(())
    }

    /// A film that was known by another id while it arrived. What was remembered goes over to it,
    /// unless the film itself was watched before.
    pub fn is_now(&self, old: &str, film: &Film) -> Result<()> {
        if old == film.id {
            return Ok(());
        }
        let change = self.db.unchecked_transaction()?;
        change.execute(
            "UPDATE OR IGNORE films SET id = ?2, path = ?3, title = ?4, subtitle = ?5 WHERE id = ?1",
            params![old, film.id, film.path, film.title, film.subtitle],
        )?;
        change.execute("DELETE FROM films WHERE id = ?1", [old])?;
        change.execute("UPDATE views SET film_id = ?2 WHERE film_id = ?1", [old, &film.id])?;
        change.commit()?;
        Ok(())
    }

    /// Notes that a film is being watched, and returns the number of this view for `watched`.
    pub fn view(&self, film: &Film) -> Result<i64> {
        let sql = format!("INSERT INTO views (film_id, path, title, subtitle, started_at) VALUES (?1, ?2, ?3, ?4, {NOW})");
        self.db.execute(&sql, params![film.id, film.path, film.title, film.subtitle])?;
        Ok(self.db.last_insert_rowid())
    }

    /// Adds seconds to a view. Does nothing for one that was cleared meanwhile.
    pub fn watched(&self, view: i64, seconds: f64, finished: bool) -> Result<()> {
        let sql = "UPDATE views SET seen = seen + ?2, finished = max(finished, ?3) WHERE id = ?1";
        self.db.execute(sql, params![view, seconds, finished])?;
        Ok(())
    }

    /// Every evening, newest first. Films opened for less than a minute are left out.
    pub fn history(&self) -> Result<Vec<View>> {
        let mut query = self.db.prepare(
            "SELECT film_id, coalesce(films.path, views.path), views.title, views.subtitle, started_at, seen, finished,
                 (SELECT count(*) FROM views AS earlier WHERE earlier.film_id = views.film_id AND earlier.finished AND earlier.id <= views.id)
             FROM views LEFT JOIN films ON films.id = film_id
             WHERE seen >= ?1 OR finished ORDER BY views.id DESC LIMIT ?2",
        )?;
        let rows = query.query_map(params![A_VIEW, HISTORY_SHOWN], |row| {
            let id: String = row.get(0)?;
            let still = self.still_file(&id).filter(|file| file.is_file());
            Ok(View {
                still: still.or_else(|| self.cover_of(&id)).map(|file| file.to_string_lossy().into_owned()),
                film: Film { id, path: row.get(1)?, title: row.get(2)?, subtitle: row.get(3)? },
                started_at: row.get(4)?,
                seen: row.get(5)?,
                finished: row.get(6)?,
                time: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn cover_of(&self, id: &str) -> Option<PathBuf> {
        let key: Option<String> =
            self.db.query_row("SELECT key FROM covers WHERE film_id = ?1", [id], |row| row.get(0)).optional().ok()?;
        key.map(|key| self.covers.join(format!("{key}.jpg"))).filter(|file| file.is_file())
    }

    /// Clears the history. Places and watched marks stay.
    pub fn clear_history(&self) -> Result<()> {
        self.db.execute("DELETE FROM views", [])?;
        Ok(())
    }

    /// Takes a film off the recent list, or puts it back. Everything else about it stays.
    pub fn set_off_list(&self, id: &str, is_off: bool) -> Result<()> {
        self.db.execute("UPDATE films SET is_off_list = ?2 WHERE id = ?1", params![id, is_off])?;
        Ok(())
    }

    /// Marks a film as watched or not, by hand. Its place goes to the end or back to the start.
    /// A film never opened does not come onto the recent list by this.
    pub fn mark(&self, film: &Film, duration: f64, is_watched: bool) -> Result<()> {
        let sql = format!(
            "INSERT INTO films (id, path, title, subtitle, watched_at, duration, is_off_list) VALUES (?1, ?2, ?3, ?4, {NOW}, ?5, 1)
             ON CONFLICT (id) DO UPDATE SET path = excluded.path, duration = iif(excluded.duration > 0, excluded.duration, duration)"
        );
        self.db.execute(&sql, params![film.id, film.path, film.title, film.subtitle, duration])?;
        self.db.execute("UPDATE films SET position = iif(?2, duration, 0) WHERE id = ?1", params![film.id, is_watched])?;
        Ok(())
    }

    /// Films to carry on with. Newest first, at most 24. Missing files are left out but kept, since a disk may come back.
    pub fn recent(&self) -> Result<Vec<RecentFilm>> {
        Ok(self.recent_and_kept()?.0)
    }

    /// The recent list, and the ids of every film that has not fallen off its end. The second
    /// includes films whose file is missing, so a disk that comes back still has its stills.
    fn recent_and_kept(&self) -> Result<(Vec<RecentFilm>, HashSet<String>)> {
        let mut query = self.db.prepare(
            "SELECT id, path, title, subtitle, position, duration, watched_at, is_off_list
             FROM films ORDER BY watched_at DESC, rowid DESC",
        )?;
        let rows = query.query_map([], |row| {
            let id: String = row.get(0)?;
            let still = self.still_file(&id).filter(|p| p.is_file());
            let film = RecentFilm {
                still: still.map(|p| p.to_string_lossy().into_owned()),
                film: Film {
                    id,
                    path: row.get(1)?,
                    title: row.get(2)?,
                    subtitle: row.get(3)?,
                },
                position: row.get(4)?,
                duration: row.get(5)?,
                watched_at: row.get(6)?,
            };
            Ok((film, row.get::<_, bool>(7)?))
        })?;
        let mut films: Vec<RecentFilm> = Vec::new();
        let mut kept = HashSet::new();
        for row in rows {
            let (film, is_off_list) = row?;
            // One that was taken off can be put back, and then wants its still.
            kept.insert(film.film.id.clone());
            // A file replaced by another version has two ids and one path: the newest counts.
            let is_shown = films.iter().any(|f| f.film.path == film.film.path);
            if !is_shown && !is_off_list && !is_finished(film.position, film.duration) && Path::new(&film.film.path).exists() {
                films.push(film);
            }
            if films.len() == RECENT {
                break;
            }
        }
        Ok((films, kept))
    }

    /// Removes everything remembered about one film, its still included.
    pub fn forget(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM films WHERE id = ?1", [id])?;
        self.drop_old_stills()
    }

    /// Where the still of a film goes, in a folder that exists. None when there should be no still:
    /// the film was forgotten while it played, or the id cannot be a file name.
    pub fn still_path(&self, id: &str) -> Result<Option<PathBuf>> {
        let sql = "SELECT EXISTS (SELECT 1 FROM films WHERE id = ?1)";
        let is_known: bool = self.db.query_row(sql, [id], |row| row.get(0))?;
        let Some(file) = self.still_file(id).filter(|_| is_known) else {
            return Ok(None);
        };
        fs::create_dir_all(&self.stills)?;
        Ok(Some(file))
    }

    /// Letters and digits only, so that an id can never point outside the folder.
    fn still_file(&self, id: &str) -> Option<PathBuf> {
        let is_safe =
            (1..=64).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
        is_safe.then(|| self.stills.join(format!("{id}.jpg")))
    }

    /// Deletes every still that belongs to no film in the list. Going by the folder also catches
    /// one that was written just after its film was forgotten.
    fn drop_old_stills(&self) -> Result<()> {
        let Ok(files) = fs::read_dir(&self.stills) else {
            return Ok(()); // No still was ever made.
        };
        let kept = self.recent_and_kept()?.1;
        for file in files.flatten().map(|entry| entry.path()) {
            let is_still = file.extension().is_some_and(|e| e == "jpg");
            let id = file.file_stem().unwrap_or_default().to_string_lossy();
            if is_still && !kept.contains(id.as_ref()) {
                // One that cannot be deleted now is tried again next time.
                let _ = fs::remove_file(&file);
            }
        }
        Ok(())
    }

    /// Adds covers, lengths and places to a library just read. Returns the films to make a cover for,
    /// the first of every folder before the second of any, because a folder shows its first.
    pub fn fill_library(&self, folder: &mut LibraryFolder) -> Result<Vec<Missing>> {
        let mut known = HashMap::new();
        let mut query = self.db.prepare("SELECT key, film_id, duration FROM covers")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            known.insert(row.get::<_, String>(0)?, (row.get::<_, String>(1)?, row.get::<_, f64>(2)?));
        }
        // A film is found by its content, or by its path until its content is known.
        let mut places = HashMap::new();
        let mut query = self.db.prepare("SELECT id, path, position, duration FROM films ORDER BY watched_at")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let place = (row.get::<_, f64>(2)?, row.get::<_, f64>(3)?);
            places.insert(row.get::<_, String>(0)?, place);
            places.insert(row.get::<_, String>(1)?, place);
        }
        let mut missing = Vec::new();
        self.fill_folder(folder, &known, &places, &mut missing);
        missing.sort_by_key(|(at, _)| *at);
        Ok(missing.into_iter().map(|(_, film)| film).collect())
    }

    fn fill_folder(
        &self,
        folder: &mut LibraryFolder,
        known: &HashMap<String, (String, f64)>,
        places: &HashMap<String, (f64, f64)>,
        missing: &mut Vec<(usize, Missing)>,
    ) {
        for (at, film) in folder.films.iter_mut().enumerate() {
            // One remembered from a drive that is away. Its picture may have been deleted since.
            film.cover = film.cover.take().filter(|cover| Path::new(cover).is_file());
            let key = cover_key(Path::new(&film.path));
            let read = key.as_ref().and_then(|key| known.get(key));
            let place = read.and_then(|(id, _)| places.get(id)).or_else(|| places.get(&film.path));
            if let Some((_, duration)) = read {
                film.duration = *duration;
            }
            if let Some(&(position, duration)) = place {
                film.position = resume_position(position, duration);
                film.watched = is_finished(position, duration);
                if duration > 0.0 {
                    film.duration = duration;
                }
            }
            let Some(key) = key else { continue };
            let file = self.covers.join(format!("{key}.jpg"));
            if file.is_file() {
                film.cover = Some(file.to_string_lossy().into_owned());
            }
            if read.is_none() && film.ready {
                missing.push((at, Missing { path: film.path.clone().into(), key, cover: file }));
            }
        }
        for inner in &mut folder.folders {
            self.fill_folder(inner, known, places, missing);
        }
    }

    /// Notes that a file was read for the library, with or without a cover, so it is not read again.
    /// A film the viewer already knows from another place gets its new path, and is recent again.
    pub fn covered(&self, film: &Missing, id: &str, duration: f64) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO covers VALUES (?1, ?2, ?3)", params![film.key, id, duration])?;
        let sql = "SELECT path FROM films WHERE id = ?1";
        let old: Option<String> = self.db.query_row(sql, [id], |row| row.get(0)).optional()?;
        if old.is_some_and(|old| !Path::new(&old).exists()) {
            self.db.execute("UPDATE films SET path = ?2 WHERE id = ?1", params![id, film.path.to_string_lossy()])?;
        }
        Ok(())
    }

    /// The folders the viewer added, in the order they were added.
    pub fn places(&self) -> Result<Vec<Place>> {
        let mut query = self.db.prepare("SELECT path, seen FROM places ORDER BY rowid")?;
        let rows = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))?;
        let place = |(path, seen): (String, Option<String>)| Place { path: path.into(), seen: seen.and_then(|seen| serde_json::from_str(&seen).ok()) };
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().map(place).collect())
    }

    pub fn add_place(&self, path: &Path) -> Result<()> {
        self.db.execute("INSERT OR IGNORE INTO places (path) VALUES (?1)", [path.to_string_lossy()])?;
        Ok(())
    }

    /// Takes a folder off the library. Nothing in it is touched.
    pub fn remove_place(&self, path: &Path) -> Result<()> {
        self.db.execute("DELETE FROM places WHERE path = ?1", [path.to_string_lossy()])?;
        Ok(())
    }

    /// Keeps what is in the added folders that are there now, covers and all.
    pub fn remember_places(&self, library: &LibraryFolder, places: &[LibraryPlace]) -> Result<()> {
        for place in places.iter().filter(|place| place.state == LibraryPlaceState::Here) {
            let Some(folder) = library.folders.iter().find(|folder| folder.path == place.path) else { continue };
            let Ok(seen) = serde_json::to_string(folder) else { continue };
            self.db.execute("UPDATE places SET seen = ?2 WHERE path = ?1 AND seen IS NOT ?2", params![place.path, seen])?;
        }
        Ok(())
    }

    /// Deletes the covers of films that are no longer in the library. They are quickly made again.
    /// A film on a drive that is away is known by the cover it had.
    pub fn drop_old_covers(&self, folder: &LibraryFolder) -> Result<()> {
        fn keys(folder: &LibraryFolder, into: &mut HashSet<String>) {
            let had = |film: &LibraryFilm| Some(Path::new(film.cover.as_ref()?).file_stem()?.to_string_lossy().into_owned());
            into.extend(folder.films.iter().filter_map(|film| cover_key(Path::new(&film.path)).or_else(|| had(film))));
            folder.folders.iter().for_each(|inner| keys(inner, into));
        }
        let mut kept = HashSet::new();
        keys(folder, &mut kept);
        let mut query = self.db.prepare("SELECT key FROM covers")?;
        let known: Vec<String> = query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        for key in known.iter().filter(|key| !kept.contains(*key)) {
            self.db.execute("DELETE FROM covers WHERE key = ?1", [key])?;
            let _ = fs::remove_file(self.covers.join(format!("{key}.jpg")));
        }
        Ok(())
    }

    /// The saved settings, with the default for anything never changed.
    pub fn settings(&self) -> Result<Settings> {
        let mut query = self.db.prepare("SELECT name, value FROM settings")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut settings = Settings::default();
        for row in rows {
            let (name, value): (String, String) = row?;
            // One value that cannot be read must not take the others with it.
            if let Ok(patch) = serde_json::from_str(&format!("{{\"{name}\":{value}}}")) {
                apply(&mut settings, patch);
            }
        }
        Ok(settings)
    }

    /// Changes the given fields and returns the result.
    pub fn set_settings(&self, patch: &SettingsPatch) -> Result<Settings> {
        let change = self.db.unchecked_transaction()?;
        if let Ok(serde_json::Value::Object(fields)) = serde_json::to_value(patch) {
            for (name, value) in fields.iter().filter(|(_, value)| !value.is_null()) {
                change.execute(
                    "INSERT OR REPLACE INTO settings (name, value) VALUES (?1, ?2)",
                    params![name, value.to_string()],
                )?;
            }
        }
        change.commit()?;
        self.settings()
    }
}

fn apply(settings: &mut Settings, patch: SettingsPatch) {
    fn set<T>(field: &mut T, value: Option<T>) {
        if let Some(value) = value {
            *field = value;
        }
    }
    let SettingsPatch { audio_languages, subtitle_languages, subtitles, heights, play_next, volume, library_order, subtitle_look, clear_voices, night_sound, name, knows_torrents, online_details, online_subtitles } =
        patch;
    set(&mut settings.audio_languages, audio_languages);
    set(&mut settings.subtitle_languages, subtitle_languages);
    set(&mut settings.subtitles, subtitles);
    set(&mut settings.heights, heights);
    set(&mut settings.play_next, play_next);
    set(&mut settings.volume, volume);
    set(&mut settings.library_order, library_order);
    set(&mut settings.subtitle_look, subtitle_look);
    set(&mut settings.clear_voices, clear_voices);
    set(&mut settings.night_sound, night_sound);
    set(&mut settings.name, name);
    set(&mut settings.knows_torrents, knows_torrents);
    set(&mut settings.online_details, online_details);
    set(&mut settings.online_subtitles, online_subtitles);
}

/// Damage only. A busy file or a full disk says nothing about the content.
fn is_damage(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

/// Renames the database and its two side files, so nothing is lost and a new one can start.
fn set_aside(path: &Path) -> Result<()> {
    let seconds = SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
    let with = |ending: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(ending);
        PathBuf::from(name)
    };
    let free = (seconds..).map(|n| format!(".damaged-{n}")).find(|mark| !with(mark).exists());
    let mark = free.unwrap_or_default();
    fs::rename(path, with(&mark))?;
    for side in ["-wal", "-shm"] {
        if with(side).exists() {
            fs::rename(with(side), with(&format!("{mark}{side}")))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SubtitleMode;

    struct Place {
        folder: tempfile::TempDir,
        store: Store,
    }

    fn place() -> Place {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path().join("data/store.sqlite")).unwrap();
        Place { folder, store }
    }

    impl Place {
        /// A film whose file exists, opened now.
        fn open(&self, id: &str) -> Film {
            let path = self.folder.path().join(format!("{id}.mkv"));
            fs::write(&path, id).unwrap();
            let film = Film {
                id: id.into(),
                path: path.to_string_lossy().into(),
                title: id.to_uppercase(),
                subtitle: None,
            };
            self.store.opened(&film).unwrap();
            // The clock counts in milliseconds.
            std::thread::sleep(Duration::from_millis(3));
            film
        }

        /// Writes a still, as the engine does.
        fn still(&self, id: &str) -> PathBuf {
            let path = self.store.still_path(id).unwrap().unwrap();
            fs::write(&path, "picture").unwrap();
            path
        }

        fn recent(&self) -> Vec<String> {
            self.store.recent().unwrap().into_iter().map(|f| f.film.id).collect()
        }
    }

    #[test]
    fn where_a_film_starts() {
        const MINUTE: f64 = 60.0;
        for (length, position, start) in [
            // A film of two and a half hours.
            (150.0, 59.0, 0.0),
            (150.0, 61.0, 58.0),
            (150.0, 142.0 * MINUTE, 142.0 * MINUTE - 3.0),
            (150.0, 143.0 * MINUTE, 0.0),
            // 50 minutes: finished with 3 minutes left.
            (50.0, 46.9 * MINUTE, 46.9 * MINUTE - 3.0),
            (50.0, 47.1 * MINUTE, 0.0),
            // 20 minutes: finished with 72 seconds left.
            (20.0, 59.0, 0.0),
            (20.0, 18.7 * MINUTE, 18.7 * MINUTE - 3.0),
            (20.0, 18.9 * MINUTE, 0.0),
            // A clip of 2 minutes.
            (2.0, 5.0, 0.0),
            (2.0, 60.0, 57.0),
            // Past the end, and a length that is not known.
            (20.0, 21.0 * MINUTE, 0.0),
            (0.0, 30.0, 0.0),
            (0.0, 100.0, 97.0),
        ] {
            let found = resume_position(position, length * MINUTE);
            assert!((found - start).abs() < 0.001, "{length} min at {position} s: {found}");
        }
    }

    #[test]
    fn a_film_keeps_its_place_and_choices() {
        let place = place();
        assert_eq!(place.store.saved("a").unwrap(), Saved::default());
        let film = place.open("a");
        place.store.save_position("a", 100.5, 5000.0).unwrap();
        place.store.save_position("a", 120.5, 0.0).unwrap();
        place.store.save_audio("a", 3).unwrap();
        place.store.save_subtitle("a", SavedSubtitle::Off).unwrap();
        place.store.save_delays("a", 0.1, -0.5).unwrap();
        let mut expected = Saved {
            position: 120.5,
            duration: 5000.0,
            audio_id: Some(3),
            subtitle: Some(SavedSubtitle::Off),
            audio_delay: 0.1,
            subtitle_delay: -0.5,
        };
        assert_eq!(place.store.saved("a").unwrap(), expected);

        // Moved, renamed and opened again, in a new run of the app.
        place.store.save_subtitle("a", SavedSubtitle::Track(7)).unwrap();
        expected.subtitle = Some(SavedSubtitle::Track(7));
        let store = Store::open(place.folder.path().join("data/store.sqlite")).unwrap();
        let moved = place.folder.path().join("moved.mkv").to_string_lossy().into_owned();
        fs::rename(&film.path, &moved).unwrap();
        store.opened(&Film { path: moved.clone(), title: "New".into(), ..film }).unwrap();
        assert_eq!(store.saved("a").unwrap(), expected);
        let recent = store.recent().unwrap();
        assert_eq!((recent.len(), recent[0].film.path.as_str()), (1, moved.as_str()));
        assert_eq!((recent[0].position, recent[0].duration), (120.5, 5000.0));
    }

    #[test]
    fn a_picked_subtitle_is_kept_by_number_or_by_name() {
        let file = |id, path: &str| ExternalSubtitle {
            id,
            path: path.into(),
            language: None,
            is_forced: false,
            is_hearing_impaired: false,
        };
        let beside = [file(10_000, "/films/a.en.srt"), file(10_001, "/films/Subs/2_é.srt")];
        let place = place();
        place.open("a");
        for (id, expected) in [
            (None, SavedSubtitle::Off),
            (Some(3), SavedSubtitle::Track(3)),
            (Some(10_000), SavedSubtitle::File("a.en.srt".into())),
            (Some(10_001), SavedSubtitle::File("2_é.srt".into())),
            (Some(20_000), SavedSubtitle::Track(20_000)),
        ] {
            let choice = SavedSubtitle::picked(id, &beside);
            assert_eq!(choice, expected);
            place.store.save_subtitle("a", choice).unwrap();
            assert_eq!(place.store.saved("a").unwrap().subtitle, Some(expected));
        }
    }

    #[test]
    fn recent_is_newest_first_and_leaves_out_missing_files() {
        let place = place();
        let a = place.open("a");
        place.open("b");
        place.open("c");
        assert_eq!(place.recent(), ["c", "b", "a"]);
        place.store.save_position("a", 10.0, 100.0).unwrap();
        assert_eq!(place.recent(), ["a", "c", "b"]);

        fs::remove_file(&a.path).unwrap();
        assert_eq!(place.recent(), ["c", "b"]);
        fs::write(&a.path, "back").unwrap();
        assert_eq!(place.recent(), ["a", "c", "b"]);

        let time = place.store.recent().unwrap()[0].watched_at.clone();
        assert!(time.len() == 24 && time.ends_with('Z') && time.contains('T'), "{time}");
    }

    #[test]
    fn recent_stops_at_24_and_shows_a_path_once() {
        let place = place();
        for n in 0..30 {
            place.open(&format!("film{n}"));
        }
        assert_eq!(place.recent().len(), 24);
        let film = place.open("film29");
        place.store.opened(&Film { id: "other version".into(), ..film }).unwrap();
        let recent = place.recent();
        assert_eq!((recent[0].as_str(), recent[1].as_str()), ("other version", "film28"));
    }

    #[test]
    fn a_forgotten_film_stays_forgotten_while_it_plays() {
        let place = place();
        place.open("a");
        place.store.forget("a").unwrap();
        place.store.save_position("a", 10.0, 100.0).unwrap();
        place.store.save_audio("a", 1).unwrap();
        assert!(place.recent().is_empty());
        assert_eq!(place.store.saved("a").unwrap(), Saved::default());
    }

    #[test]
    fn a_still_shows_once_its_file_exists() {
        let place = place();
        place.open("a");
        let path = place.store.still_path("a").unwrap().unwrap();
        assert_eq!(path, place.folder.path().join("data/stills/a.jpg"));
        assert!(path.parent().unwrap().is_dir());
        assert_eq!(place.store.recent().unwrap()[0].still, None);
        place.still("a");
        let shown = place.store.recent().unwrap()[0].still.clone();
        assert_eq!(shown.as_deref(), path.to_str());
    }

    #[test]
    fn forgetting_a_film_deletes_its_still() {
        let place = place();
        place.open("a");
        place.open("b");
        let (a, b) = (place.still("a"), place.still("b"));
        place.store.forget("a").unwrap();
        assert!(!a.exists() && b.exists());
        assert_eq!(place.store.still_path("a").unwrap(), None, "no new one while it still plays");

        // Asked for before forgetting, written after.
        fs::write(&a, "late").unwrap();
        place.open("b");
        assert!(!a.exists() && b.exists());
    }

    #[test]
    fn stills_go_when_films_fall_off_the_list() {
        let place = place();
        let first = place.open("first");
        let unplugged = place.open("unplugged");
        let stills = [place.still("first"), place.still("unplugged")];
        fs::remove_file(&unplugged.path).unwrap();
        let note = stills[0].with_file_name("note.txt");
        fs::write(&note, "not a still").unwrap();
        for n in 0..23 {
            place.open(&format!("film{n}"));
        }
        // 23 newer films, and "first" is the last of 24. The missing one keeps its still.
        assert_eq!(place.recent().last().unwrap(), "first");
        assert!(stills.iter().all(|s| s.exists()));

        place.open("film23");
        assert!(stills.iter().all(|s| !s.exists()));
        assert!(note.exists() && Path::new(&first.path).exists());
        assert_eq!(place.store.saved("first").unwrap(), Saved::default());
    }

    #[test]
    fn an_id_never_points_outside_the_stills_folder() {
        let place = place();
        let long = "a".repeat(65);
        for id in ["", "..", "../a", "/etc/a", "a/b", "a\\b", "a.b", "a b", "é", "a\0", &long] {
            let film = Film { id: id.into(), path: "/x".into(), title: "X".into(), subtitle: None };
            place.store.opened(&film).unwrap();
            assert_eq!(place.store.still_path(id).unwrap(), None, "{id:?}");
        }
        // The ids made here are always safe.
        let film = place.open("a");
        let real = crate::identify(&film.path).unwrap();
        place.store.opened(&real).unwrap();
        assert!(place.store.still_path(&real.id).unwrap().is_some());
    }

    #[test]
    fn settings_change_one_field_at_a_time() {
        let place = place();
        assert_eq!(place.store.settings().unwrap(), Settings::default());
        let patch = serde_json::from_str(r#"{"subtitles":"off","audioLanguages":["jpn","eng"]}"#).unwrap();
        place.store.set_settings(&patch).unwrap();
        let patch = SettingsPatch { volume: Some(0.5), ..SettingsPatch::default() };
        let expected = Settings {
            subtitles: SubtitleMode::Off,
            audio_languages: vec!["jpn".into(), "eng".into()],
            volume: 0.5,
            ..Settings::default()
        };
        assert_eq!(place.store.set_settings(&patch).unwrap(), expected);

        // One value from elsewhere that makes no sense leaves the others alone.
        place.store.db.execute("UPDATE settings SET value = '7' WHERE name = 'subtitles'", []).unwrap();
        let expected = Settings { subtitles: SubtitleMode::On, ..expected };
        assert_eq!(place.store.settings().unwrap(), expected);
    }

    #[test]
    fn taken_off_the_list_is_not_forgotten() {
        let place = place();
        let a = place.open("a");
        place.open("b");
        place.store.save_position("a", 200.0, 5000.0).unwrap();
        let still = place.still("a");
        place.store.set_off_list("a", true).unwrap();
        place.open("b");
        assert_eq!(place.recent(), ["b"]);
        assert_eq!(place.store.saved("a").unwrap().position, 200.0);
        assert!(still.exists(), "it can be put back");
        place.store.set_off_list("a", false).unwrap();
        assert_eq!(place.recent(), ["b", "a"]);
        place.store.set_off_list("a", true).unwrap();
        place.store.opened(&a).unwrap();
        assert_eq!(place.recent()[0], "a", "watching it again brings it back");
    }

    #[test]
    fn a_finished_film_is_nothing_to_carry_on_with() {
        let place = place();
        place.open("a");
        place.store.save_position("a", 4990.0, 5000.0).unwrap();
        assert!(place.recent().is_empty());
    }

    #[test]
    fn marks_by_hand() {
        let place = place();
        let film = Film { id: "new".into(), path: "/new.mkv".into(), title: "New".into(), subtitle: None };
        place.store.mark(&film, 5000.0, true).unwrap();
        assert!(is_finished(place.store.saved("new").unwrap().position, 5000.0));
        place.store.mark(&film, 0.0, false).unwrap();
        assert_eq!(place.store.saved("new").unwrap(), Saved { duration: 5000.0, ..Saved::default() });
        assert!(place.recent().is_empty());

        // One that is on the list stays where it was in it.
        let a = place.open("a");
        place.open("b");
        place.store.save_audio("a", 2).unwrap();
        place.store.mark(&a, 5000.0, false).unwrap();
        assert_eq!(place.recent(), ["b", "a"]);
        assert_eq!(place.store.saved("a").unwrap().audio_id, Some(2));
    }

    #[test]
    fn history_counts_what_was_watched() {
        let place = place();
        let (a, b) = (place.open("a"), place.open("b"));
        let watch = |film: &Film, seconds: f64, finished| {
            let view = place.store.view(film).unwrap();
            place.store.watched(view, seconds / 2.0, false).unwrap();
            place.store.watched(view, seconds / 2.0, finished).unwrap();
            view
        };
        watch(&a, 5000.0, true);
        watch(&b, 20.0, false);
        watch(&b, 700.0, false);
        let last = watch(&a, 3000.0, true);
        let seen = |store: &Store| -> Vec<_> {
            store.history().unwrap().into_iter().map(|v| (v.film.id, v.seen, v.finished, v.time)).collect()
        };
        assert_eq!(
            seen(&place.store),
            [("a".into(), 3000.0, true, 2), ("b".into(), 700.0, false, 0), ("a".into(), 5000.0, true, 1)]
        );
        // Forgetting the film keeps the evening. Clearing keeps the place.
        place.store.forget("b").unwrap();
        assert_eq!(seen(&place.store).len(), 3);
        place.store.save_position("a", 300.0, 5000.0).unwrap();
        place.store.clear_history().unwrap();
        place.store.watched(last, 60.0, true).unwrap();
        assert!(place.store.history().unwrap().is_empty());
        assert_eq!(place.store.saved("a").unwrap().position, 300.0);
    }

    #[test]
    fn a_store_from_before_the_history_is_brought_up_to_date() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("store.sqlite");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(SCHEMA).unwrap();
        old.execute_batch(COVERS).unwrap();
        old.execute("INSERT INTO films (id, path, title, position, duration, watched_at) VALUES ('a', ?1, 'A', 90, 5000, 'x')", [path.to_str()]).unwrap();
        old.pragma_update(None, "user_version", 2).unwrap();
        drop(old);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.recent().unwrap()[0].position, 90.0);
        assert!(store.history().unwrap().is_empty());
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("store.sqlite");
        let garbage = "not a database, but someone may want it. ".repeat(100);
        for round in 1..=2 {
            fs::write(&path, &garbage).unwrap();
            let store = Store::open(&path).unwrap();
            assert!(store.recent().unwrap().is_empty());
            drop(store);
            let kept: Vec<_> = fs::read_dir(folder.path())
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.to_string_lossy().contains(".damaged-"))
                .collect();
            assert_eq!(kept.len(), round);
            assert!(kept.iter().all(|p| fs::read_to_string(p).unwrap() == garbage));
        }
    }

    #[test]
    fn damage_in_the_middle_is_noticed() {
        let place = place();
        for n in 0..200 {
            let film = Film {
                id: format!("{n}"),
                path: "x".repeat(200),
                title: String::new(),
                subtitle: None,
            };
            place.store.opened(&film).unwrap();
        }
        let Place { folder, store } = place;
        drop(store);
        let path = folder.path().join("data/store.sqlite");
        let mut bytes = fs::read(&path).unwrap();
        let (start, end) = (bytes.len() / 4, bytes.len() / 2);
        bytes[start..end].fill(0xAA);
        fs::write(&path, bytes).unwrap();
        let store = Store::open(&path).unwrap();
        assert!(store.recent().unwrap().is_empty());
        assert!(fs::read_dir(folder.path().join("data"))
            .unwrap()
            .any(|e| e.unwrap().file_name().to_string_lossy().contains(".damaged-")));
    }

    #[test]
    fn a_store_from_a_newer_version_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("store.sqlite");
        Store::open(&path).unwrap().db.pragma_update(None, "user_version", VERSION + 1).unwrap();
        assert!(matches!(Store::open(&path), Err(Error::NewerStore)));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn write_ahead_logging_is_on() {
        let mode: String =
            place().store.db.pragma_query_value(None, "journal_mode", |row| row.get(0)).unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn a_film_that_arrived_keeps_its_place() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path().join("a.db")).unwrap();
        let film = |id: &str| Film { id: id.into(), path: format!("/{id}.mkv"), title: "A".into(), subtitle: None };
        store.opened(&film("old")).unwrap();
        store.save_position("old", 50.0, 100.0).unwrap();
        store.is_now("old", &film("new")).unwrap();
        assert_eq!((store.saved("new").unwrap().position, store.saved("old").unwrap().position), (50.0, 0.0));
        store.opened(&film("other")).unwrap();
        store.is_now("other", &film("new")).unwrap();
        assert_eq!(store.saved("new").unwrap().position, 50.0);
    }
}
