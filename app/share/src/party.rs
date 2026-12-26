//! Watching together. The host's computer holds the room, and every friend has one link to it.
//! Friends fetch the film from each other as well, but that is the swarm's business.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use iroh::endpoint::{RecvStream, SendStream};
use iroh::EndpointId;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use tokio::time::{sleep, timeout};

use crate::automatic::{Automatic, Quality, START_WITH};
use crate::film::clean_name;
use crate::invite::Invite;
use crate::lighter::Copies;
use crate::maker::{self, Source};
use crate::wire::{self, Beside, FilmCard, Lighter, Order, Person, PersonState, Refusal, ToFriend, ToHost, Wants, ROOM, VERSION};
use crate::Share;

/// The host and three friends.
const SEATS: usize = 3;
/// 3, 2, 1. Long enough for every player to open the film.
const COUNTDOWN: f64 = 3000.0;
/// Later orders only need to reach everybody before they count.
const NOTICE: f64 = 300.0;
/// After a jump the players need this long to get there. Shorter, and the slow ones start behind.
const JUMP_NOTICE: f64 = 1200.0;
/// Nobody holds up the others for longer than this, and not twice in a minute.
const PATIENCE: Duration = Duration::from_secs(15);
const SPARED: Duration = Duration::from_secs(60);
const LONGEST_WORDS: usize = 500;
const LONGEST_NAME: usize = 30;

pub struct Party {
    pub turn: u64,
    pub invite: Invite,
    /// Host: friends can find this computer, so the invite may be shown.
    pub is_open: bool,
    pub my_id: String,
    pub my_name: String,
    /// Null for a friend until the host has answered.
    pub film: Option<FilmCard>,
    pub host_name: String,
    pub stage: Stage,
    pub people: Vec<Person>,
    pub order: Order,
    /// When every player has got to the place of the last jump.
    arrives: f64,
    pub said: Vec<Said>,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// Host: the film is being read. Friend: looking for the host.
    Opening(f64),
    /// Friend: the host waits for an answer.
    Choosing,
    /// Friend: waiting for the host's yes.
    Asked,
    /// In the room.
    In,
    /// Friend: the link to the host is lost. Tried again all the time.
    HostAway,
    Refused(Refusal),
    Ended,
    Failed(String),
}

pub enum Role {
    Host { subtitles: Vec<Beside>, lighter: Lighter, seats: HashMap<EndpointId, Seat> },
    Friend { wants: Option<Wants>, keep: bool, subtitles: Vec<Beside>, to: Option<UnboundedSender<ToHost>>, clock: Clock },
}

/// What is inside a film, as far as lighter copies need it.
pub struct Inside {
    pub source: Source,
    /// Text subtitles: which one of them, counted from 0, the words for its name such as "eng.forced", and whether it is ASS.
    pub words: Vec<(usize, String, bool)>,
}

pub struct Seat {
    person: Person,
    /// Waits for the film itself, and not only for a lighter copy.
    keeps: bool,
    admitted: bool,
    ready: bool,
    to: Option<UnboundedSender<ToFriend>>,
    spared_until: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub from: String,
    pub name: String,
    pub text: String,
}

/// How far the host's clock is from this one. The quickest of the last answers tells it best.
#[derive(Default)]
pub struct Clock(Vec<(f64, f64)>);

impl Clock {
    fn heard(&mut self, sent: f64, host: f64, now: f64) {
        self.0.push((now - sent, host - (sent + now) / 2.0));
        if self.0.len() > 8 {
            self.0.remove(0);
        }
    }

    pub fn offset(&self) -> f64 {
        self.0.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |best| best.1)
    }
}

impl Party {
    fn seats(&mut self) -> Option<&mut HashMap<EndpointId, Seat>> {
        match &mut self.role {
            Role::Host { seats, .. } => Some(seats),
            Role::Friend { .. } => None,
        }
    }

    /// Host: tells everybody who is here.
    fn tell_people(&mut self) {
        let me = Person { id: self.my_id.clone(), name: self.my_name.clone(), state: PersonState::Ready, wants: Wants::Nothing, have: 1.0 };
        let Role::Host { seats, .. } = &self.role else { return };
        let mut friends: Vec<Person> = seats.values().map(|seat| seat.person.clone()).collect();
        friends.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        self.people = std::iter::once(me).chain(friends).collect();
        let people = self.people.iter().filter(|p| !matches!(p.state, PersonState::Choosing | PersonState::Asking)).cloned().collect();
        self.tell(&ToFriend::People { people });
    }

    /// Host: tells everybody who was let in.
    fn tell(&self, message: &ToFriend) {
        let Role::Host { seats, .. } = &self.role else { return };
        for to in seats.values().filter(|seat| seat.admitted).filter_map(|seat| seat.to.as_ref()) {
            let _ = to.send(message.clone());
        }
    }

    fn set_order(&mut self, order: Order) {
        self.order = order;
        self.tell(&ToFriend::Order { order: self.order.clone() });
    }

    fn hear(&mut self, said: Said) {
        self.said.push(said);
        if self.said.len() > 200 {
            self.said.remove(0);
        }
    }

    /// Host: somebody pressed play, pause, or jumped.
    fn control(&mut self, by: String, playing: bool, position: f64, now: f64) {
        let first = !self.order.started;
        // Before the start only the host's own button counts.
        if first && by != self.my_name {
            return;
        }
        if self.people.len() > 1 && (position - self.order.position_at(now)).abs() > 2.0 {
            self.arrives = now + JUMP_NOTICE;
        }
        let at = if first { now + COUNTDOWN } else { (now + NOTICE).max(if playing { self.arrives } else { 0.0 }) };
        self.set_order(Order { started: true, playing, position: position.max(0.0), at, by, waiting: None });
    }
}

/// The last words of a subtitle's name, with the language and the ending: "eng.forced.srt".
fn ends_of(name: &str) -> String {
    let words: Vec<_> = name.split('.').skip(1).collect();
    words[words.len().saturating_sub(3)..].join(".")
}

fn is_subtitle(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ending)| scoutvision_core::SUBTITLES.contains(&ending.to_ascii_lowercase().as_str()))
}

fn tidy(text: &str, longest: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(longest).collect();
    clean.trim().to_owned()
}

impl Share {
    fn begin(&self, party: impl FnOnce(u64) -> Party) -> u64 {
        self.leave();
        let mut state = self.state();
        state.turn += 1;
        let turn = state.turn;
        state.party = Some(party(turn));
        turn
    }

    /// Does something with the party, if it is still the same one.
    fn with_party<T>(&self, turn: u64, work: impl FnOnce(&mut Party) -> T) -> Option<T> {
        let done = self.state().party.as_mut().filter(|party| party.turn == turn).map(work);
        self.changed();
        done
    }

    fn turn(&self) -> u64 {
        self.state().turn
    }

    // The host.

    /// Opens a party for a film of this computer. The invite comes as soon as it works, while the film is still being read.
    /// `inside` is what the maker of lighter copies needs to know. None when the film is not fit for it.
    pub async fn host(&self, film: FilmCard, path: PathBuf, subtitles: Vec<Beside>, inside: Option<Inside>, name: &str) -> Result<()> {
        let id = self.net().await?.id();
        let name = tidy(name, LONGEST_NAME);
        let lighter = self.make_lighter(&film, inside);
        let turn = self.begin(|turn| Party {
            turn,
            invite: Invite::new(id),
            is_open: false,
            my_id: id.to_string(),
            host_name: name.clone(),
            my_name: name,
            film: Some(film.clone()),
            stage: Stage::Opening(0.0),
            people: vec![],
            order: Order::default(),
            arrives: 0.0,
            said: vec![],
            role: Role::Host { subtitles, lighter, seats: HashMap::new() },
        });
        self.with_party(turn, Party::tell_people);
        let me = self.clone();
        self.0.runtime.spawn(async move {
            while let Err(error) = me.can_be_found().await {
                eprintln!("friends cannot find this computer yet: {error:#}");
                sleep(Duration::from_secs(3)).await;
            }
            me.with_party(turn, |party| party.is_open = true);
        });
        let me = self.clone();
        let read = move |done: f64| me.with_party(turn, |party| party.stage = Stage::Opening(done)).is_some();
        let offered = self.offer(film, path, read).await;
        self.with_party(turn, |party| party.stage = offered.as_ref().map_or_else(|error| Stage::Failed(error.to_string()), |()| Stage::In));
        offered
    }

    /// Gets ready to make lighter copies. Nothing is made before a friend asks.
    fn make_lighter(&self, film: &FilmCard, inside: Option<Inside>) -> Lighter {
        let (Some(tool), Some(Inside { source, words })) = (self.0.config.maker.clone(), inside) else { return vec![] };
        let rungs = maker::ladder(source.width, film.pace() / 125.0);
        if rungs.is_empty() {
            return rungs;
        }
        if let Some(copies) = self.state().copies.get(&film.id) {
            return copies.rungs.clone();
        }
        let copies = match Copies::new(tool, source, rungs.clone(), film.duration, self.0.config.data.join("lighter").join(&film.id)) {
            Ok(copies) => copies,
            Err(error) => {
                eprintln!("no lighter copies: {error}");
                return vec![];
            }
        };
        {
            let mut state = self.state();
            state.copies.clear();
            state.copies.insert(film.id.clone(), copies.clone());
        }
        self.0.runtime.spawn(async move { copies.read_words(&words, "film").await });
        rungs
    }

    /// A friend's link to the room, for as long as it lasts.
    pub(crate) async fn friend_came(&self, who: EndpointId, mut to: SendStream, mut from: RecvStream) -> Result<()> {
        to.set_priority(1)?;
        let hello = timeout(Duration::from_secs(20), wire::read(&mut from)).await??;
        let ToHost::Hello { version, secret, name } = hello else { bail!("no greeting") };
        let (tell, mut told) = unbounded_channel();
        let turn = self.turn();
        let greeted = self.with_party(turn, |party| {
            if version != VERSION {
                return Err(if version < VERSION { Refusal::MyVersionIsOld } else { Refusal::TheirVersionIsOld });
            }
            let (invite, film, host) = (party.invite.clone(), party.film.clone(), party.my_name.clone());
            let seats = party.seats().filter(|_| invite.secret == secret).ok_or(Refusal::Ended)?;
            if !seats.contains_key(&who) && seats.len() >= SEATS {
                return Err(Refusal::Full);
            }
            let name = Some(tidy(&name, LONGEST_NAME)).filter(|name| !name.is_empty()).unwrap_or("A friend".into());
            let seat = seats.entry(who).or_insert_with(|| Seat {
                person: Person { id: who.to_string(), name: name.clone(), state: PersonState::Choosing, wants: Wants::Nothing, have: 0.0 },
                keeps: true,
                admitted: false,
                ready: false,
                to: None,
                spared_until: Instant::now(),
            });
            seat.person.name = name;
            seat.to = Some(tell.clone());
            Ok((host, film.ok_or(Refusal::Ended)?, tell.clone()))
        });
        let (host, film, mine) = match greeted.unwrap_or(Err(Refusal::Ended)) {
            Ok(greeted) => greeted,
            Err(why) => {
                wire::write(&mut to, &ToFriend::Refused { why }).await?;
                to.finish()?;
                let _ = to.stopped().await;
                return Ok(());
            }
        };
        wire::write(&mut to, &ToFriend::Welcome { host, film }).await?;
        drop(tell);
        let writer = self.0.runtime.spawn(async move {
            while let Some(message) = told.recv().await {
                let is_last = matches!(message, ToFriend::Ended | ToFriend::Refused { .. });
                wire::write(&mut to, &message).await?;
                if is_last {
                    to.finish()?;
                    let _ = to.stopped().await;
                    break;
                }
            }
            anyhow::Ok(())
        });
        while let Ok(message) = wire::read::<ToHost>(&mut from).await {
            if matches!(message, ToHost::Bye) {
                self.with_party(turn, |party| {
                    party.seats().map(|seats| seats.remove(&who));
                    party.tell_people();
                });
                self.state().copies.values().for_each(|copies| copies.left(&who));
                break;
            }
            self.friend_says(turn, who, message);
        }
        // The seat is kept for somebody who was let in. Unless they are back already, over a newer link.
        self.with_party(turn, |party| {
            if let Some(seat) = party.seats().and_then(|seats| seats.get_mut(&who)).filter(|seat| seat.to.as_ref().is_some_and(|to| to.same_channel(&mine))) {
                seat.to = None;
                if seat.admitted {
                    seat.person.state = PersonState::Away;
                } else {
                    party.seats().map(|seats| seats.remove(&who));
                }
                party.tell_people();
            }
        });
        writer.abort();
        self.dry_from(turn, who, false);
        Ok(())
    }

    fn friend_says(&self, turn: u64, who: EndpointId, message: ToHost) {
        let now = self.clock();
        if let ToHost::Dry { dry } = message {
            return self.dry_from(turn, who, dry);
        }
        let mut admit = false;
        self.with_party(turn, |party| {
            let Some(seat) = party.seats().and_then(|seats| seats.get_mut(&who)) else { return };
            let name = seat.person.name.clone();
            match message {
                ToHost::Ping { sent } => {
                    if let Some(to) = &seat.to {
                        let _ = to.send(ToFriend::Pong { sent, clock: now });
                    }
                }
                ToHost::Choose { wants, keeps } => {
                    seat.person.wants = wants;
                    seat.keeps = keeps;
                    // Somebody who was let in before does not have to ask again.
                    admit = seat.admitted;
                    if !admit {
                        seat.person.state = PersonState::Asking;
                    }
                    party.tell_people();
                }
                ToHost::Have { have, ready } if seat.admitted => {
                    // Who could start once goes on watching. Another quality or a slow minute does not change that.
                    let ready = ready || seat.ready;
                    let state = if ready { PersonState::Ready } else { PersonState::Getting };
                    let have = have.clamp(0.0, 1.0);
                    let is_news = seat.person.state != state || (seat.person.have - have).abs() >= 0.01;
                    (seat.ready, seat.person.state, seat.person.have) = (ready, state, have);
                    if is_news {
                        party.tell_people();
                    }
                }
                ToHost::Control { playing, position } if seat.admitted => party.control(name, playing, position, now),
                ToHost::Say { text } if seat.admitted => {
                    let said = Said { from: who.to_string(), name, text: tidy(&text, LONGEST_WORDS) };
                    if !said.text.is_empty() {
                        party.tell(&ToFriend::Said { from: said.from.clone(), name: said.name.clone(), text: said.text.clone() });
                        party.hear(said);
                    }
                }
                _ => {}
            }
        });
        if admit {
            self.admit(&who.to_string(), true);
        }
    }

    /// The host's answer to a friend who wants to come in.
    pub fn admit(&self, person: &str, yes: bool) {
        let Ok(who) = person.parse::<EndpointId>() else { return };
        let turn = self.turn();
        if yes {
            // Allowed before it is told, because the friend asks for the film at once.
            let film = self.with_party(turn, |party| {
                let film = party.film.as_ref()?.id.clone();
                let seat = party.seats()?.get(&who)?;
                (seat.person.wants != Wants::Nothing).then_some((film, seat.keeps))
            }).flatten();
            film.inspect(|(film, keeps)| self.send_to(film, who, *keeps));
        }
        let sends = self.with_party(turn, |party| {
            let (film, order) = (party.film.as_ref()?.id.clone(), party.order.clone());
            let Role::Host { subtitles, lighter, seats } = &mut party.role else { return None };
            if !yes {
                let seat = seats.remove(&who)?;
                let _ = seat.to?.send(ToFriend::Refused { why: Refusal::No });
                party.tell_people();
                return None;
            }
            let seat = seats.get_mut(&who)?;
            seat.admitted = true;
            seat.person.state = PersonState::Getting;
            if let Some(to) = &seat.to {
                let _ = to.send(ToFriend::Admitted { subtitles: subtitles.clone(), lighter: lighter.clone() });
                let _ = to.send(ToFriend::Order { order });
            }
            let wants = (seat.person.wants != Wants::Nothing).then_some((film, seat.keeps));
            party.tell_people();
            wants
        });
        if let Some((film, keeps)) = sends.flatten() {
            self.when_offered(film, who, keeps);
        }
    }

    /// The film may still be being read when the first friend is let in.
    fn when_offered(&self, film: String, who: EndpointId, keeps: bool) {
        let me = self.clone();
        self.0.runtime.spawn(async move {
            for _ in 0..1200 {
                if me.state().sending.contains_key(&film) {
                    return me.send_to(&film, who, keeps);
                }
                sleep(Duration::from_millis(250)).await;
            }
        });
    }

    /// Somebody's player ran dry, or has enough again. The others wait a moment for them.
    fn dry_from(&self, turn: u64, who: EndpointId, dry: bool) {
        let now = self.clock();
        let waits = self.with_party(turn, |party| {
            let order = party.order.clone();
            let seat = party.seats()?.get_mut(&who)?;
            let (name, id) = (seat.person.name.clone(), who.to_string());
            if dry {
                if !order.started || !order.playing || seat.spared_until > Instant::now() {
                    return None;
                }
                party.set_order(Order { playing: false, position: order.position_at(now), at: now, waiting: Some(id), by: name, ..order });
                return Some(());
            }
            if order.waiting == Some(id) {
                party.set_order(Order { playing: true, at: now + NOTICE, waiting: None, ..order });
            }
            None
        });
        if waits.flatten().is_none() {
            return;
        }
        let me = self.clone();
        self.0.runtime.spawn(async move {
            sleep(PATIENCE).await;
            let now = me.clock();
            me.with_party(turn, |party| {
                if party.order.waiting != Some(who.to_string()) {
                    return;
                }
                if let Some(seat) = party.seats().and_then(|seats| seats.get_mut(&who)) {
                    seat.spared_until = Instant::now() + SPARED;
                }
                party.set_order(Order { playing: true, at: now + NOTICE, waiting: None, ..party.order.clone() });
            });
        });
    }

    // A friend.

    /// Joins with an invite, and stays joined however often the link breaks.
    pub async fn join(&self, invite: &str, name: &str) -> Result<()> {
        let invite = Invite::parse(invite)?;
        let id = self.net().await?.id();
        if invite.host == id {
            bail!("This is your own invite. Send it to a friend");
        }
        let turn = self.begin(|turn| Party {
            turn,
            invite: invite.clone(),
            is_open: true,
            my_id: id.to_string(),
            my_name: tidy(name, LONGEST_NAME),
            film: None,
            host_name: String::new(),
            stage: Stage::Opening(0.0),
            people: vec![],
            order: Order::default(),
            arrives: 0.0,
            said: vec![],
            role: Role::Friend { wants: None, keep: false, subtitles: vec![], to: None, clock: Clock::default() },
        });
        let me = self.clone();
        self.0.runtime.spawn(async move { me.stay(turn, invite).await });
        self.changed();
        Ok(())
    }

    async fn stay(&self, turn: u64, invite: Invite) {
        let mut waits = [1, 1, 2, 2, 4, 8].into_iter();
        let is_over = |party: &mut Party| matches!(party.stage, Stage::Refused(_) | Stage::Ended | Stage::Failed(_));
        while self.with_party(turn, |party| !is_over(party)).unwrap_or(false) {
            match self.talk(turn, &invite).await {
                Ok(()) => waits = [1, 1, 2, 2, 4, 8].into_iter(),
                Err(error) => eprintln!("the host was not reached: {error:#}"),
            }
            let was_in = self.with_party(turn, |party| {
                if let Role::Friend { to, .. } = &mut party.role {
                    *to = None;
                }
                if party.stage == Stage::In {
                    party.stage = Stage::HostAway;
                }
                !matches!(party.stage, Stage::Refused(_) | Stage::Ended | Stage::Failed(_))
            });
            if was_in == Some(true) {
                sleep(Duration::from_secs(waits.next().unwrap_or(15))).await;
            }
        }
    }

    /// One link to the host, from hello to the end. An error when the host was not reached.
    async fn talk(&self, turn: u64, invite: &Invite) -> Result<()> {
        let link = self.reach(invite.host).await?;
        let (mut to, mut from) = link.open_bi().await?;
        // Words go before pieces of film.
        to.set_priority(1)?;
        to.write_all(&[ROOM]).await?;
        let name = self.with_party(turn, |party| party.my_name.clone()).ok_or_else(|| anyhow!("left"))?;
        wire::write(&mut to, &ToHost::Hello { version: VERSION, secret: invite.secret, name }).await?;
        let (tell, mut told) = unbounded_channel::<ToHost>();
        let writer = self.0.runtime.spawn(async move {
            while let Some(message) = told.recv().await {
                wire::write(&mut to, &message).await?;
                if matches!(message, ToHost::Bye) {
                    to.finish()?;
                    let _ = to.stopped().await;
                }
            }
            anyhow::Ok(())
        });
        let (me, pulse) = (self.clone(), tell.clone());
        let beat = self.0.runtime.spawn(async move {
            for count in 0u32.. {
                // Quickly at first, so that the clock is known before the film starts.
                if count < 6 || count % 4 == 0 {
                    let _ = pulse.send(ToHost::Ping { sent: me.clock() });
                }
                me.report_have(turn, &pulse);
                sleep(Duration::from_millis(if count < 6 { 200 } else { 500 })).await;
            }
        });
        let mut is_done = false;
        // A quiet link is a lost one: the host answers a ping every two seconds.
        while let Ok(Ok(message)) = timeout(Duration::from_secs(15), wire::read::<ToFriend>(&mut from)).await {
            let is_last = matches!(message, ToFriend::Refused { .. } | ToFriend::Ended);
            self.host_says(turn, invite.host, message, &tell);
            if is_last || self.turn() != turn {
                is_done = true;
                break;
            }
        }
        if !is_done {
            self.forget(invite.host, &link);
        }
        beat.abort();
        writer.abort();
        Ok(())
    }

    fn host_says(&self, turn: u64, host: EndpointId, message: ToFriend, tell: &UnboundedSender<ToHost>) {
        let now = self.clock();
        let mut fetch = None;
        let mut others = None;
        let mut met = None;
        self.with_party(turn, |party| {
            let Role::Friend { wants, keep, subtitles, to, clock } = &mut party.role else { return };
            match message {
                ToFriend::Welcome { host, film } => {
                    *to = Some(tell.clone());
                    (party.host_name, party.film) = (tidy(&host, LONGEST_NAME), Some(film));
                    // Back after a lost link: the answer has not changed.
                    party.stage = match wants {
                        Some(wants) => {
                            let _ = tell.send(ToHost::Choose { wants: *wants, keeps: *keep || *wants == Wants::Film });
                            Stage::Asked
                        }
                        None => Stage::Choosing,
                    };
                }
                ToFriend::Refused { why } => party.stage = Stage::Refused(why),
                ToFriend::Admitted { subtitles: beside, lighter } => {
                    *subtitles = beside;
                    party.stage = Stage::In;
                    if wants.is_some_and(|wants| wants != Wants::Nothing) {
                        fetch = party.film.clone().map(|film| (film, subtitles.clone(), party.host_name.clone(), *keep, *wants == Some(Wants::Watch), lighter));
                    }
                }
                ToFriend::People { people } => {
                    let mine = &party.my_id;
                    let has_pieces = |p: &&Person| p.id != *mine && p.wants != Wants::Nothing;
                    let ids = people.iter().filter(has_pieces).filter_map(|p| p.id.parse::<EndpointId>().ok()).filter(|id| *id != host).collect::<Vec<_>>();
                    let everybody = people.iter().filter(|p| p.id != *mine).filter_map(|p| p.id.parse::<EndpointId>().ok()).collect::<Vec<_>>();
                    met = Some(everybody);
                    others = party.film.as_ref().map(|film| (film.id.clone(), ids));
                    party.people = people;
                }
                ToFriend::Order { order } => party.order = order,
                ToFriend::Pong { sent, clock: theirs } => clock.heard(sent, theirs, now),
                ToFriend::Said { from, name, text } => party.hear(Said { from, name: tidy(&name, LONGEST_NAME), text: tidy(&text, LONGEST_WORDS) }),
                ToFriend::Ended => party.stage = Stage::Ended,
            }
        });
        if let Some((film, subtitles, from, keep, watch, lighter)) = fetch {
            let me = self.clone();
            let automatic = (watch && !lighter.is_empty()).then(|| self.watch_automatically(&film, lighter, host));
            let automatic = automatic.and_then(|made| made.inspect_err(|error| eprintln!("no automatic quality: {error}")).ok());
            self.0.runtime.spawn(async move {
                if let Some(automatic) = &automatic {
                    // What starts the film goes first. The list of a long film is larger than its first minutes in 240.
                    me.lay_out_words(automatic, &subtitles).await;
                    for _ in 0..240 {
                        if automatic.can_start() {
                            break;
                        }
                        sleep(Duration::from_millis(250)).await;
                    }
                }
                // The link may break right now. That is no reason to give up.
                for _ in 0..10 {
                    let Err(error) = me.fetch(film.clone(), subtitles.clone(), from.clone(), host, keep, watch).await else { return };
                    eprintln!("the film's list did not come: {error}");
                    sleep(Duration::from_secs(3)).await;
                    if me.turn() != turn {
                        return;
                    }
                }
                me.with_party(turn, |party| party.stage = Stage::Failed("The film could not be fetched".into()));
            });
        }
        if let (Some(met), Some(automatic)) = (met, self.state().automatic.as_ref()) {
            automatic.meet(met);
        }
        if let Some((film, ids)) = others {
            self.friends_with(&film, ids);
        }
    }

    /// Tells the host how much is here, and whether the film can start.
    fn report_have(&self, turn: u64, to: &UnboundedSender<ToHost>) {
        let state = self.state();
        let Some(party) = state.party.as_ref().filter(|party| party.turn == turn && party.stage == Stage::In) else { return };
        let Role::Friend { wants: Some(wants), .. } = &party.role else { return };
        let arriving = party.film.as_ref().and_then(|film| state.arriving.get(&film.id));
        let automatic = state.automatic.as_ref().filter(|automatic| automatic.is_played() && party.film.as_ref().is_some_and(|film| film.id == automatic.id));
        let (have, ready) = match (wants, arriving) {
            (Wants::Nothing, _) => (1.0, true),
            // How much of the start is here, until it is.
            (Wants::Watch, _) if automatic.is_some_and(|parts| !parts.can_start()) => (automatic.map_or(0.0, |parts| parts.ahead() / START_WITH).min(0.99), false),
            (Wants::Watch, _) if automatic.is_some() => (automatic.map_or(0.0, |parts| parts.have().0), true),
            (_, None) => (0.0, false),
            (Wants::Watch, Some(film)) => (film.swarm.have(), film.can_start()),
            (Wants::Film, Some(film)) => (film.swarm.have(), film.swarm.is_whole()),
        };
        let _ = to.send(ToHost::Have { have, ready });
    }

    /// A friend's answer to "How would you like to watch?"
    pub fn choose(&self, choice: Wants, keep_it: bool) {
        self.with_party(self.turn(), |party| {
            let Role::Friend { wants, keep, to, .. } = &mut party.role else { return };
            (*wants, *keep) = (Some(choice), keep_it);
            party.stage = Stage::Asked;
            if let Some(to) = to {
                let _ = to.send(ToHost::Choose { wants: choice, keeps: keep_it || choice == Wants::Film });
            }
        });
    }

    /// The viewer wants the film in the library after all, so the host waits for that too.
    pub(crate) fn tell_keeping(&self) {
        self.with_party(self.turn(), |party| {
            if let Role::Friend { wants: Some(wants), keep, to: Some(to), .. } = &mut party.role {
                *keep = true;
                let _ = to.send(ToHost::Choose { wants: *wants, keeps: true });
            }
        });
    }

    /// Puts the subtitles where the player looks for them. Those inside the film follow when they are read out.
    async fn lay_out_words(&self, automatic: &Arc<Automatic>, beside: &[Beside]) {
        let folder = automatic.folder().join("subtitles");
        let lay = |words: &[Beside]| {
            for (at, word) in words.iter().enumerate() {
                // Named after the film they lie beside. What follows the first full stop tells the language.
                let Some(name) = clean_name(&word.name).filter(|name| is_subtitle(name)) else { continue };
                let rest = name.strip_prefix("film.").map(str::to_owned).unwrap_or_else(|| format!("{at}.{}", ends_of(&name)));
                let _ = std::fs::write(folder.join(format!("film.{rest}")), &word.bytes);
            }
        };
        let _ = std::fs::create_dir_all(&folder);
        lay(beside);
        // The film can start without them, so nobody waits long.
        match timeout(Duration::from_secs(8), self.fetch_words(automatic)).await {
            Ok(Ok(words)) => lay(&words),
            Ok(Err(error)) => eprintln!("the subtitles inside the film did not come: {error}"),
            Err(_) => eprintln!("the subtitles inside the film were not ready in time"),
        }
    }

    // Everybody.

    /// Play, pause or a jump, for everyone.
    pub fn control(&self, playing: bool, position: f64) {
        let now = self.clock();
        self.with_party(self.turn(), |party| match &party.role {
            Role::Host { .. } => party.control(party.my_name.clone(), playing, position, now),
            Role::Friend { to, .. } => {
                if let Some(to) = to {
                    let _ = to.send(ToHost::Control { playing, position });
                }
            }
        });
    }

    /// This computer's player ran dry, or has enough again.
    pub fn dry(&self, dry: bool) {
        self.with_party(self.turn(), |party| {
            if let Role::Friend { to: Some(to), .. } = &party.role {
                let _ = to.send(ToHost::Dry { dry });
            }
        });
        // The line did not carry the film itself after all.
        if let Some(automatic) = self.state().automatic.as_ref().filter(|automatic| dry && automatic.quality() == Quality::Automatic) {
            automatic.play_full(false);
        }
    }

    pub fn say(&self, text: &str) {
        let text = tidy(text, LONGEST_WORDS);
        if text.is_empty() {
            return;
        }
        self.with_party(self.turn(), |party| match &party.role {
            Role::Host { .. } => {
                let said = Said { from: party.my_id.clone(), name: party.my_name.clone(), text };
                party.tell(&ToFriend::Said { from: said.from.clone(), name: said.name.clone(), text: said.text.clone() });
                party.hear(said);
            }
            Role::Friend { to: Some(to), .. } => drop(to.send(ToHost::Say { text })),
            Role::Friend { .. } => {}
        });
    }

    /// Leaves the party. The host ends it for everybody. Films under way go on.
    pub fn leave(&self) {
        let party = {
            let mut state = self.state();
            state.turn += 1;
            state.party.take()
        };
        match party.as_ref().map(|party| &party.role) {
            Some(Role::Host { seats, .. }) => seats.values().filter_map(|seat| seat.to.as_ref()).for_each(|to| drop(to.send(ToFriend::Ended))),
            Some(Role::Friend { to: Some(to), .. }) => drop(to.send(ToHost::Bye)),
            _ => {}
        }
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quickest_answer_sets_the_clock() {
        let mut clock = Clock::default();
        clock.heard(0.0, 5200.0, 400.0); // Slow, and late on the way back.
        clock.heard(1000.0, 6010.0, 1020.0);
        assert_eq!(clock.offset(), 5000.0);
    }

    #[test]
    fn words_are_tidied() {
        assert_eq!(tidy("  a\nb\u{7}  ", 10), "a b");
        assert_eq!(tidy("äöüß", 2), "äö");
    }
}
