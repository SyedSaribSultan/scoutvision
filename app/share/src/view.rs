//! Everything the interface shows about sharing, in one piece.

use serde::Serialize;

use crate::automatic::{Automatic, Quality};
use crate::lighter::Copies;
use crate::links::LinkView;
use crate::party::{Party, Role, Stage as PartyIs};
use crate::transfer::{Arriving, Sending, Stage};
use crate::wire::{Order, Person, PersonState, Refusal, Wants};
use crate::{FilmCard, Share};

/// Seconds of film to have before it starts. Fewer led to a stop in the tests.
const START_WITH: f64 = 30.0;
/// The full film must come in this much faster than it plays.
const EASILY: f64 = 1.4;
const SAFELY: f64 = 1.15;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub party: Option<PartyView>,
    pub arriving: Vec<ArrivingView>,
    pub sending: Vec<SendingView>,
    /// Automatic quality, for a film watched while it arrives. None when the host cannot make lighter copies.
    pub quality: Option<QualityView>,
    /// What the link leads to that the viewer is looking at.
    pub link: Option<LinkView>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityView {
    /// The film's id.
    pub id: String,
    pub chosen: Quality,
    /// The lines of what is shown now, such as 1080. None for the film itself, or before the first part.
    pub lines: Option<u32>,
    pub is_full: bool,
    /// The best the host can make.
    pub best: u32,
    pub can_start: bool,
    /// The parts that are here, as fractions of the film.
    pub spans: Vec<(f64, f64)>,
}

/// Where a party's film is opened from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opens {
    /// This computer has the film.
    Mine,
    /// The film itself, while it arrives.
    Film,
    /// Its lighter copies.
    Lighter,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartyView {
    pub is_host: bool,
    /// None for a moment, until friends can find this computer.
    pub invite: Option<String>,
    pub my_id: String,
    pub host_name: String,
    pub film: Option<FilmCard>,
    #[serde(flatten)]
    pub stage: PartyStage,
    pub people: Vec<Person>,
    pub order: Order,
    /// Milliseconds until the film starts, while it is being counted down.
    pub starts_in: f64,
    pub said: Vec<SaidView>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "stage", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PartyStage {
    /// The host's film is being read, or the friend looks for the host.
    Opening { done: f64 },
    Choosing,
    Asked,
    In,
    HostAway,
    Refused { why: Refusal },
    Ended,
    Failed { message: String },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaidView {
    pub from: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Friend,
    Web,
    Torrent,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrivingView {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub subtitle: Option<String>,
    /// A friend's name, or the name of a site.
    pub from: String,
    pub size: u64,
    /// 0 while nobody knows, for a film from a link.
    pub duration: f64,
    /// 0 to 1.
    pub have: f64,
    pub keep: bool,
    #[serde(flatten)]
    pub state: ArrivingState,
    /// It can start now, and will most likely run through.
    pub can_start: bool,
    /// It can start now, but may stop on the way.
    pub has_start: bool,
    /// The first and the last bytes are here, so a player can say what it is.
    pub has_ends: bool,
    /// Seconds until then, when that is known.
    pub starts_in: Option<f64>,
    /// The parts that are here, as fractions of the film.
    pub spans: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ArrivingState {
    /// Nobody who has it is there.
    Waiting,
    Arriving { seconds_left: Option<f64> },
    Paused,
    NoSpace { needs: u64, free: u64 },
    Checking,
    Whole,
    InLibrary { path: String },
    /// The site no longer has the film. Another link to it goes on where this one ended.
    Ended,
    Failed { message: String },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendingView {
    pub id: String,
    pub title: String,
    #[serde(flatten)]
    pub state: SendingState,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SendingState {
    /// Some of the film is with nobody else yet.
    Needed { seconds_left: Option<f64> },
    /// The friends can finish among themselves.
    MayLeave,
    /// Friends still lack something, but nobody is fetching.
    Waiting,
    Paused,
    /// The film was moved or changed.
    Changed,
    Done,
}

/// What this computer's player should be doing right now.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub playing: bool,
    pub position: f64,
}

/// How far a film is, whatever brings it.
#[derive(Default)]
pub struct Progress {
    pub size: u64,
    /// Bytes a second, and seconds. A film from a link has 0 seconds until somebody looked.
    pub pace: f64,
    pub duration: f64,
    /// 0 to 1.
    pub have: f64,
    /// Bytes from the start on without a gap, and whether the end is here.
    pub ahead: u64,
    pub has_end: bool,
    pub speed: f64,
    /// Those it comes from right now.
    pub people: usize,
    pub spans: Vec<(f64, f64)>,
}

impl Progress {
    /// Seconds to wait before a start that runs through. None while the speed is not known.
    fn wait(&self) -> Option<f64> {
        let size = self.size as f64;
        let missing_start = ((START_WITH * self.pace).min(size) - self.ahead as f64).max(0.0);
        if self.have >= 1.0 {
            return Some(0.0);
        }
        if self.speed <= 0.0 || self.duration <= 0.0 {
            return None;
        }
        // What is here already counts, so the wait gets shorter all the time.
        let through = if self.speed >= EASILY * self.pace { 0.0 } else { SAFELY * (1.0 - self.have) * size / self.speed - self.duration };
        Some((missing_start / self.speed).max(through).max(0.0))
    }

    fn has_start(&self) -> bool {
        self.has_end && self.ahead as f64 >= (START_WITH * self.pace).min(self.size as f64)
    }

    fn can_start(&self) -> bool {
        self.has_start() && self.wait().is_some_and(|wait| wait < 1.0)
    }

    fn seconds_left(&self) -> Option<f64> {
        (self.speed > 0.0).then(|| (1.0 - self.have) * self.size as f64 / self.speed)
    }
}

impl Stage {
    /// A film on its way as the interface shows it. `can_watch` is false for several films at once.
    #[allow(clippy::too_many_arguments)]
    pub fn view(&self, kind: Kind, film: &FilmCard, from: String, keep: bool, paused: bool, can_watch: bool, is_there: bool, progress: Progress) -> ArrivingView {
        let state = match self {
            Self::Arriving if paused => ArrivingState::Paused,
            Self::Arriving if !is_there => ArrivingState::Waiting,
            Self::Arriving => ArrivingState::Arriving { seconds_left: progress.seconds_left() },
            Self::NoSpace { free } => ArrivingState::NoSpace { needs: film.size, free: *free },
            Self::Checking => ArrivingState::Checking,
            Self::Whole => ArrivingState::Whole,
            Self::InLibrary(path) => ArrivingState::InLibrary { path: path.to_string_lossy().into_owned() },
            Self::Ended => ArrivingState::Ended,
            Self::Failed(message) => ArrivingState::Failed { message: message.clone() },
        };
        ArrivingView {
            id: film.id.clone(),
            kind,
            title: film.title.clone(),
            subtitle: film.subtitle.clone(),
            from,
            size: film.size,
            duration: film.duration,
            have: progress.have,
            keep,
            can_start: can_watch && progress.can_start(),
            has_ends: can_watch && progress.has_end && progress.ahead > 0,
            has_start: can_watch && progress.has_start(),
            starts_in: progress.wait().filter(|_| can_watch),
            spans: progress.spans,
            state,
        }
    }
}

impl Arriving {
    fn progress(&self) -> Progress {
        let film = &self.note.film;
        Progress {
            size: film.size,
            pace: film.pace(),
            duration: film.duration,
            have: self.swarm.have(),
            ahead: self.swarm.ahead_of(0),
            has_end: self.swarm.ahead_of(self.swarm.pieces.size - 1) > 0,
            speed: self.swarm.speeds().0,
            people: 0,
            spans: self.swarm.spans(),
        }
    }

    pub fn can_start(&self) -> bool {
        self.progress().can_start()
    }

    fn view(&self, live: usize) -> ArrivingView {
        let kind = if self.web.is_some() { Kind::Web } else { Kind::Friend };
        let is_there = self.web.as_ref().map_or(live > 0, |web| !web.is_silent());
        self.stage.view(kind, &self.note.film, self.note.from.clone(), self.note.keep, self.note.paused, true, is_there, self.progress())
    }
}

impl Sending {
    fn view(&self, copies: Option<&Copies>) -> SendingView {
        let speed = self.swarm.speeds().1;
        let only_here = self.swarm.only_here() as f64;
        let state = if copies.is_some_and(Copies::are_used) && self.swarm.everyone_has_it() {
            // Somebody watches a lighter copy, for as long as the film lasts.
            SendingState::Needed { seconds_left: None }
        } else if self.swarm.everyone_has_it() {
            SendingState::Done
        } else if !self.offer.is_unchanged() {
            SendingState::Changed
        } else if self.offer.paused {
            SendingState::Paused
        } else if only_here == 0.0 {
            SendingState::MayLeave
        } else if speed == 0.0 {
            SendingState::Waiting
        } else {
            SendingState::Needed { seconds_left: Some(only_here / speed) }
        };
        SendingView { id: self.offer.film.id.clone(), title: self.offer.film.title.clone(), state }
    }
}

impl Automatic {
    fn view(&self) -> QualityView {
        let is_full = !self.is_played();
        QualityView {
            id: self.id.clone(),
            chosen: self.quality(),
            lines: self.shows().filter(|_| !is_full),
            is_full,
            best: self.lighter.last().map_or(0, |rung| rung.lines),
            can_start: self.can_start(),
            spans: self.have().1,
        }
    }
}

impl Party {
    fn view(&self, now: f64) -> PartyView {
        let stage = match &self.stage {
            PartyIs::Opening(done) => PartyStage::Opening { done: *done },
            PartyIs::Choosing => PartyStage::Choosing,
            PartyIs::Asked => PartyStage::Asked,
            PartyIs::In => PartyStage::In,
            PartyIs::HostAway => PartyStage::HostAway,
            PartyIs::Refused(why) => PartyStage::Refused { why: *why },
            PartyIs::Ended => PartyStage::Ended,
            PartyIs::Failed(message) => PartyStage::Failed { message: message.clone() },
        };
        PartyView {
            is_host: matches!(self.role, Role::Host { .. }),
            invite: self.is_open.then(|| self.invite.to_string()),
            my_id: self.my_id.clone(),
            host_name: self.host_name.clone(),
            film: self.film.clone(),
            stage,
            people: self.people.clone(),
            starts_in: if self.order.playing { (self.order.at - self.room_clock(now)).max(0.0) } else { 0.0 },
            order: self.order.clone(),
            said: self.said.iter().map(|s| SaidView { from: s.from.clone(), name: s.name.clone(), text: s.text.clone() }).collect(),
        }
    }

    fn room_clock(&self, now: f64) -> f64 {
        match &self.role {
            Role::Host { .. } => now,
            Role::Friend { clock, .. } => now + clock.offset(),
        }
    }
}

impl Share {
    pub fn view(&self) -> View {
        let now = self.clock();
        let room = self.room();
        let state = self.state();
        View {
            party: state.party.as_ref().map(|party| party.view(now)),
            arriving: {
                let films = state.arriving.values().filter(|film| film.note.decided);
                let films = films.map(|film| film.view(state.live.get(&film.note.film.id).copied().unwrap_or(0)));
                films.chain(state.torrents.values().map(|torrent| torrent.view(self.0.torrents.get()))).collect()
            },
            link: state.link_view(room),
            // A film nobody was let in for is not being sent.
            sending: state.sending.values().filter(|s| !s.swarm.allowed().is_empty()).map(|s| s.view(state.copies.get(&s.offer.film.id).map(|copies| &**copies))).collect(),
            quality: state.automatic.as_ref().map(|automatic| automatic.view()),
        }
    }

    /// Where the film should be, once the party has started. None while there is nothing to follow.
    pub fn target(&self) -> Option<Target> {
        let now = self.clock();
        let state = self.state();
        let party = state.party.as_ref().filter(|party| party.order.started && matches!(party.stage, PartyIs::In | PartyIs::HostAway))?;
        let now = party.room_clock(now);
        // Until the shared moment everybody stands still at the first picture.
        let playing = party.order.playing && now >= party.order.at;
        Some(Target { playing, position: party.order.position_at(now) })
    }

    /// The film of the party, once this computer may open it: the film, and where it comes from.
    pub fn film_to_open(&self) -> Option<(FilmCard, Opens)> {
        let state = self.state();
        let party = state.party.as_ref().filter(|party| party.stage == PartyIs::In)?;
        let film = party.film.clone()?;
        match &party.role {
            Role::Host { .. } => Some((film, Opens::Mine)),
            Role::Friend { wants: Some(Wants::Nothing), .. } => Some((film, Opens::Mine)),
            Role::Friend { .. } => {
                let mine = party.people.iter().find(|p| p.id == party.my_id)?;
                let lighter = state.automatic.as_ref().is_some_and(|automatic| automatic.id == film.id && automatic.is_played());
                (mine.state == PersonState::Ready).then_some((film, if lighter { Opens::Lighter } else { Opens::Film }))
            }
        }
    }
}
