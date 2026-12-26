//! ScoutVision without a window and without an engine. The shell calls this, in this order:
//!
//! ```text
//! let film   = identify(path)?;                      // id, title, subtitle. Reads under 1 MB
//! let probe  = ... sv_probe(path) ...;
//! let beside = subtitles_beside(path);               // also EngineOpen.externalSubtitles
//! let saved  = store.saved(&film.id)?;               // place, choices, delays. Default when new
//! let tracks = choose_tracks(&probe, &beside, &settings, &saved);
//! let start  = resume_position(saved.position, saved.duration);
//! store.opened(&film)?;                              // now in the recent list
//! store.save_position(&film.id, position, duration)?; // every 5 seconds, on pause, on closing
//! store.still_path(&film.id)?                        // where sv_still writes, after stopping. None: skip it
//! neighbours(path)                                   // the films before and after it
//! ```
//!
//! The library is a folder. `read_library(folder)` reads it, `store.fill_library(&mut folder)` adds covers and
//! places, and returns the films that have no cover yet. Make one with the engine, then call `store.covered`.
//! Folders added by the viewer, `store.places()`, are read with `read_places` and put in with `join_places`.
//!
//! - **Choices.** Call `save_audio` and `save_subtitle` only when the viewer picks a track by hand.
//!   A subtitle choice is made with `SavedSubtitle::picked(id, &beside)`.
//! - **Store.** `Store` can move between threads but not be shared. Keep it in a `Mutex`.
//! - **Blocking.** Everything here reads the disk directly. Nothing starts a thread.

mod brought;
pub mod contract;
mod error;
mod folder;
mod identity;
mod language;
mod library;
mod places;
mod store;
mod title;
mod tracks;

pub use brought::brought;
pub use contract::*;
pub use error::{Error, Result};
pub use folder::{is_sample, natural_order, neighbours, subtitles_beside, with_kept, KEPT, SUBTITLES, VIDEO};
pub use identity::{id_of, identify, named, samples};
pub use language::{canonical, two_letters};
pub use library::{read_library, Missing, LIBRARY};
pub use places::{join_places, read_places, why_not, Place};
pub use store::{resume_position, Saved, SavedSubtitle, Store};
pub use title::Name;
pub use tracks::{choose_tracks, TrackChoice};
