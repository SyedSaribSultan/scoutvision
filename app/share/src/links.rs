//! What a link leads to, and what the viewer does with it. A link is an address on the web, a magnet link or a
//! torrent file. The viewer always brings it: nothing here searches for films.

use std::path::Path;
use std::time::{Duration, Instant};

use scoutvision_core::named;
use serde::Serialize;
use tokio::task::AbortHandle;

use crate::arriving::{Arrival, SPARE};
use crate::film::Pieces;
use crate::torrents::Listing;
use crate::transfer::Stage;
use crate::wire::FilmCard;
use crate::{web, Share};

/// The link the viewer is looking at. There is one at a time.
pub struct Link {
    is: Is,
    since: Instant,
    /// Counts links, so that a late answer to an old one can tell that nobody waits for it.
    turn: u64,
    work: Option<AbortHandle>,
}

enum Is {
    Looking { torrent: bool },
    /// The film is in the list of those on their way, but nothing more than its ends is fetched yet.
    Film { id: String },
    Torrent(Listing),
    Failed(Trouble),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    NotALink,
    WebPage,
    NoVideo,
    Ended,
    NoAnswer,
    /// It is on its way already.
    Already,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "stage", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LinkView {
    Looking { torrent: bool, seconds: u64 },
    Found(FoundView),
    Failed { why: Trouble },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundView {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    /// The site. None for a torrent.
    pub from: Option<String>,
    /// 0 while nobody knows.
    pub duration: f64,
    /// One, or several to choose from.
    pub films: Vec<FileView>,
    pub subtitles: usize,
    /// Files that are neither, and stay away.
    pub others: usize,
    /// What the disk has room for, with something left over.
    pub room: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    /// Its number in the torrent.
    pub index: usize,
    pub name: String,
    pub size: u64,
    /// Not a sample or a trailer.
    pub chosen: bool,
}

/// For the clipboard and for dropped text: whether this could lead to a film.
pub fn is_link(text: &str) -> bool {
    let text = text.trim();
    let start: String = text.chars().take(8).collect::<String>().to_ascii_lowercase();
    !text.contains(char::is_whitespace) && (start.starts_with("magnet:?") || start.starts_with("http://") || start.starts_with("https://"))
}

impl Share {
    /// Finds out what a link leads to. The answer comes with the view.
    pub fn look(&self, link: &str) {
        let link = link.trim().to_owned();
        if !is_link(&link) {
            self.put_link(Is::Failed(Trouble::NotALink));
            return;
        }
        let torrent = link.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("magnet:"));
        self.search(torrent, |me, turn| async move {
            let found = if torrent { me.look_at_torrent(link.into()).await } else { me.look_at_address(link).await };
            me.answer_link(turn, found);
        });
    }

    /// The same for a torrent file.
    pub fn look_at_file(&self, path: &Path) {
        let path = path.to_owned();
        self.search(true, |me, turn| async move {
            let found = match tokio::fs::read(path).await {
                Ok(bytes) => me.look_at_torrent(bytes.into()).await,
                Err(_) => Err(Trouble::NoVideo),
            };
            me.answer_link(turn, found);
        });
    }

    fn search<F: std::future::Future<Output = ()> + Send + 'static>(&self, torrent: bool, work: impl FnOnce(Self, u64) -> F) {
        let turn = self.put_link(Is::Looking { torrent });
        let work = self.0.runtime.spawn(work(self.clone(), turn)).abort_handle();
        if let Some(link) = self.state().link.as_mut().filter(|link| link.turn == turn) {
            link.work = Some(work);
        }
    }

    fn put_link(&self, is: Is) -> u64 {
        self.drop_link();
        let turn = {
            let mut state = self.state();
            state.turn += 1;
            let turn = state.turn;
            state.link = Some(Link { is, since: Instant::now(), turn, work: None });
            turn
        };
        self.changed();
        turn
    }

    fn answer_link(&self, turn: u64, found: Result<Option<Is>, Trouble>) {
        {
            let mut state = self.state();
            let Some(link) = state.link.as_mut().filter(|link| link.turn == turn) else {
                drop(state);
                // Nobody waits for it any more.
                if let Ok(Some(Is::Film { id })) = found {
                    self.remove(&id);
                }
                return;
            };
            match found {
                Ok(Some(is)) => link.is = is,
                Ok(None) => state.link = None,
                Err(why) => link.is = Is::Failed(why),
            }
        }
        self.changed();
    }

    /// None when the link only gave a film that had stopped its new address.
    async fn look_at_address(&self, link: String) -> Result<Option<Is>, Trouble> {
        let client = web::client().map_err(|_| Trouble::NoAnswer)?;
        let found = match web::look(&client, &link).await? {
            web::Target::Film(found) => found,
            web::Target::Torrent(bytes) => return self.look_at_torrent(bytes.into()).await,
        };
        let known = self.state().arriving.get(&found.id).map(|arriving| (arriving.stage.clone(), arriving.note.clone()));
        let is_new = known.is_none();
        let note = match known {
            Some((Stage::Ended, note)) => Arrival { web: Some(link), ..note },
            Some((Stage::InLibrary(_), _)) | None => {
                let (title, subtitle) = named(&found.file);
                let film = FilmCard { id: found.id.clone(), title, subtitle, file: found.file, size: found.size, duration: 0.0 };
                let pieces = Pieces { size: found.size, piece: web::PIECE, hashes: vec![] };
                Arrival { film, pieces, subtitles: vec![], friends: vec![], from: found.host, web: Some(link), decided: false, keep: false, watch: true, paused: false }
            }
            Some(_) => return Err(Trouble::Already),
        };
        self.receive_new(note).map_err(|_| Trouble::NoAnswer)?;
        Ok(is_new.then_some(Is::Film { id: found.id }))
    }

    async fn look_at_torrent(&self, source: crate::torrents::Source) -> Result<Option<Is>, Trouble> {
        let listing = self.list_torrent(source).await?;
        if self.has_torrent(&listing.id) {
            return Err(Trouble::Already);
        }
        if listing.films.is_empty() {
            return Err(Trouble::NoVideo);
        }
        Ok(Some(Is::Torrent(listing)))
    }

    /// The viewer wants it: to keep, or only to watch. `chosen` are the numbers of a torrent's films.
    pub fn take_link(&self, chosen: &[usize], keep: bool) {
        let Some(link) = self.state().link.take() else { return };
        match link.is {
            Is::Film { id } => self.decide(&id, keep),
            Is::Torrent(listing) => {
                let me = self.clone();
                let chosen = chosen.to_vec();
                self.0.runtime.spawn(async move {
                    if let Err(error) = me.take_torrent(listing, chosen, keep).await {
                        eprintln!("the torrent did not start: {error:#}");
                        me.put_link(Is::Failed(Trouble::NoAnswer));
                    }
                });
            }
            Is::Looking { .. } | Is::Failed(_) => {}
        }
        self.changed();
    }

    /// The viewer does not want it after all.
    pub fn drop_link(&self) {
        let Some(link) = self.state().link.take() else { return };
        if let Some(work) = link.work {
            work.abort();
        }
        if let Is::Film { id } = link.is {
            self.remove(&id);
        }
        self.changed();
    }

    pub(crate) fn room(&self) -> u64 {
        fs4::available_space(&self.0.config.library).unwrap_or(0).saturating_sub(SPARE)
    }
}

impl crate::State {
    pub(crate) fn link_view(&self, room: u64) -> Option<LinkView> {
        let link = self.link.as_ref()?;
        Some(match &link.is {
            Is::Looking { torrent } => LinkView::Looking { torrent: *torrent, seconds: link.since.elapsed().max(Duration::ZERO).as_secs() },
            Is::Failed(why) => LinkView::Failed { why: *why },
            Is::Film { id } => {
                let note = &self.arriving.get(id)?.note;
                LinkView::Found(FoundView {
                    id: id.clone(),
                    title: note.film.title.clone(),
                    subtitle: note.film.subtitle.clone(),
                    from: Some(note.from.clone()),
                    duration: note.film.duration,
                    films: vec![FileView { index: 0, name: note.film.file.clone(), size: note.film.size, chosen: true }],
                    subtitles: 0,
                    others: 0,
                    room,
                })
            }
            Is::Torrent(listing) => {
                let (title, subtitle) = listing.names();
                LinkView::Found(FoundView {
                    id: listing.id.clone(),
                    title,
                    subtitle,
                    from: None,
                    duration: 0.0,
                    films: listing.films.clone(),
                    subtitles: listing.subtitles.len(),
                    others: listing.others,
                    room,
                })
            }
        })
    }
}


#[cfg(test)]
mod tests {
    use super::is_link;

    #[test]
    fn links() {
        for good in ["https://archive.org/a.mp4", " HTTP://a.org/x \n", "magnet:?xt=urn:btih:abc"] {
            assert!(is_link(good), "{good}");
        }
        for bad in ["", "hello", "https://a.org/x and more", "file:///etc/passwd", "scoutvision://party/x"] {
            assert!(!is_link(bad), "{bad}");
        }
    }
}
