//! Sending films between friends, and watching them together. docs/SHARING.md says why it works this way.
//!
//! `Share` is the only door. The shell calls it, hears that something changed, and asks for the `View`.

mod arriving;
mod automatic;
mod film;
mod invite;
mod lighter;
mod limit;
mod links;
mod maker;
mod party;
mod serve;
mod swarm;
mod torrents;
mod transfer;
mod view;
mod web;
mod wire;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use iroh::address_lookup::{AddressLookup, AddressLookupBuilder, PkarrResolver};
use iroh::endpoint::{presets, Connection, RecvStream, SendStream};
use iroh::{Endpoint, EndpointId, RelayMode, SecretKey};
use tokio::sync::OnceCell;
use tokio::time::timeout;

use crate::automatic::Automatic;
use crate::lighter::Copies;
use crate::limit::Limit;
use crate::links::Link;
use crate::party::Party;
use crate::serve::Address;
use crate::swarm::Swarm;
use crate::torrents::{Torrent, Torrents};
use crate::transfer::{Arriving, Sending};

pub use iroh::address_lookup::memory::MemoryLookup as AddressBook;

pub use crate::automatic::Quality;
pub use crate::links::{is_link, FileView, FoundView, LinkView, Trouble};
pub use crate::maker::Source;
pub use crate::party::Inside;
pub use crate::view::{Opens, QualityView, ArrivingState, ArrivingView, Kind, PartyStage, PartyView, SaidView, SendingState, SendingView, Target, View};
pub use crate::wire::{Beside, FilmCard, Order, Person, PersonState, Refusal, Wants};

/// Letters in the id of a film.
const ID: usize = 32;

#[derive(Clone)]
pub enum Network {
    /// Finds friends through iroh's free public service.
    Internet,
    /// Only this computer, for checks. Everybody shares one address book.
    Here(AddressBook),
}

pub struct Config {
    /// Where this computer's key and the offers are kept.
    pub data: PathBuf,
    /// Where whole films go.
    pub library: PathBuf,
    pub network: Network,
    /// The small ffmpeg that makes lighter copies. Without it friends get the film itself or nothing.
    pub maker: Option<PathBuf>,
    /// The most to send, in bytes a second. None means four fifths of what the line can do.
    pub upload: Option<f64>,
    /// Called whenever the view may be different. Often, so it must be quick.
    pub changed: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Clone)]
pub struct Share(Arc<Inner>);

/// For the clipboard: whether this could be joined.
pub fn is_invite(text: &str) -> bool {
    invite::Invite::parse(text).is_ok()
}

struct Inner {
    config: Config,
    limit: Arc<Limit>,
    born: Instant,
    /// Work goes on here, also when a button on the main thread began it.
    runtime: tokio::runtime::Handle,
    /// Friends are reached through this.
    net: OnceCell<Endpoint>,
    /// The player reads from here.
    address: OnceCell<Address>,
    torrents: OnceCell<Torrents>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    party: Option<Party>,
    /// Counts parties and links, so that a task of an old one can tell that it is over.
    turn: u64,
    arriving: BTreeMap<String, Arriving>,
    sending: BTreeMap<String, Sending>,
    torrents: BTreeMap<String, Torrent>,
    link: Option<Link>,
    /// Lighter copies made here for friends.
    copies: HashMap<String, Arc<Copies>>,
    /// Lighter copies watched here.
    automatic: Option<Arc<Automatic>>,
    /// Who each arriving film is being fetched from, so that nobody is asked twice.
    links: HashSet<(String, EndpointId)>,
    /// How many of those answer right now.
    live: HashMap<String, usize>,
    /// One link to each friend, for the room and for films. Finding a way through the internet takes time.
    ways: HashMap<EndpointId, Connection>,
}

impl Share {
    /// Must be called inside a tokio runtime. Goes on with everything that was under way.
    /// Without anything under way nothing touches the internet.
    pub fn start(config: Config) -> Self {
        // Parts of lighter copies are for one evening.
        let _ = std::fs::remove_dir_all(config.data.join("lighter"));
        let limit = Arc::new(Limit::new(config.upload));
        let share = Self(Arc::new(Inner { limit, config, born: Instant::now(), runtime: tokio::runtime::Handle::current(), net: OnceCell::new(), address: OnceCell::new(), torrents: OnceCell::new(), state: Mutex::default() }));
        share.go_on();
        share
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap()
    }

    fn changed(&self) {
        (self.0.config.changed)();
    }

    /// This computer's clock, in milliseconds.
    fn clock(&self) -> f64 {
        self.0.born.elapsed().as_secs_f64() * 1000.0
    }

    /// Goes online, the first time it is needed.
    async fn net(&self) -> Result<&Endpoint> {
        let net = || async {
            let builder = match &self.0.config.network {
                Network::Internet => Endpoint::builder(presets::N0),
                Network::Here(book) => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled).address_lookup(book.clone()).bind_addr("127.0.0.1:0")?,
            };
            let endpoint = builder.secret_key(self.key()?).alpns(vec![wire::ALPN.to_vec()]).bind().await?;
            if let Network::Here(book) = &self.0.config.network {
                book.add_endpoint_info(iroh::EndpointAddr::new(endpoint.id()).with_ip_addr(endpoint.bound_sockets()[0]));
            }
            let (me, door) = (self.clone(), endpoint.clone());
            self.0.runtime.spawn(async move { me.listen(door).await });
            anyhow::Ok(endpoint)
        };
        self.0.net.get_or_try_init(net).await
    }

    async fn address_here(&self) -> Result<&Address> {
        self.0.address.get_or_try_init(Address::open).await
    }

    /// The link to a friend: the one that is open, or a new one.
    async fn reach(&self, who: EndpointId) -> Result<Connection> {
        if let Some(link) = self.state().ways.get(&who).filter(|link| link.close_reason().is_none()) {
            return Ok(link.clone());
        }
        let link = timeout(Duration::from_secs(20), self.net().await?.connect(who, wire::ALPN)).await??;
        // Two may have asked at the same time. The first one's link serves both.
        let mut state = self.state();
        let known = state.ways.entry(who).or_insert_with(|| link.clone());
        if known.close_reason().is_some() {
            *known = link;
        }
        Ok(known.clone())
    }

    /// A link that went quiet is not used again.
    fn forget(&self, who: EndpointId, link: &Connection) {
        let mut state = self.state();
        if state.ways.get(&who).is_some_and(|known| known.stable_id() == link.stable_id()) {
            state.ways.remove(&who);
        }
    }

    /// Waits until friends can find this computer. Before that an invite leads nowhere, and the friend's
    /// computer remembers that for a while.
    async fn can_be_found(&self) -> Result<()> {
        let endpoint = self.net().await?;
        if matches!(self.0.config.network, Network::Here(_)) {
            return Ok(());
        }
        endpoint.online().await;
        let book = PkarrResolver::n0_dns().into_address_lookup(endpoint)?;
        loop {
            // A question now and then stays without an answer. Then it is asked again.
            let mut answers = book.resolve(endpoint.id()).ok_or_else(|| anyhow!("no address book"))?;
            if matches!(timeout(Duration::from_secs(3), answers.next()).await, Ok(Some(Ok(_)))) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Ok(())
    }

    /// The same key for ever, so that friends find this computer again after a restart.
    fn key(&self) -> Result<SecretKey> {
        let path = self.0.config.data.join("sharing.key");
        if let Some(key) = std::fs::read(&path).ok().and_then(|bytes| <[u8; 32]>::try_from(bytes).ok()) {
            return Ok(SecretKey::from_bytes(&key));
        }
        let key = SecretKey::generate();
        std::fs::create_dir_all(&self.0.config.data)?;
        std::fs::write(&path, key.to_bytes())?;
        #[cfg(unix)]
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        Ok(key)
    }

    async fn listen(&self, endpoint: Endpoint) {
        while let Some(incoming) = endpoint.accept().await {
            let me = self.clone();
            self.0.runtime.spawn(async move {
                let link = incoming.await?;
                while let Ok((to, from)) = link.accept_bi().await {
                    let (me, who) = (me.clone(), link.remote_id());
                    tokio::spawn(async move { me.answer(who, to, from).await });
                }
                anyhow::Ok(())
            });
        }
    }

    async fn answer(&self, who: EndpointId, mut to: SendStream, mut from: RecvStream) -> Result<()> {
        let mut kind = [0];
        from.read_exact(&mut kind).await?;
        if kind[0] == wire::ROOM {
            return self.friend_came(who, to, from).await;
        }
        if kind[0] == wire::LIGHT {
            return self.give_part(who, to, from).await;
        }
        let mut id = [0; ID];
        from.read_exact(&mut id).await?;
        let id = std::str::from_utf8(&id)?;
        if kind[0] == wire::WORDS {
            let copies = self.state().copies.get(id).filter(|copies| copies.allows(&who)).cloned().ok_or_else(|| anyhow!("no lighter copies"))?;
            while copies.words.get().is_none() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            wire::write(&mut to, copies.words.get().expect("waited for above")).await?;
            to.finish()?;
            let _ = to.stopped().await;
            return Ok(());
        }
        let swarm = self.film_for(id, &who).ok_or_else(|| anyhow!("this film is not for them"))?;
        match kind[0] {
            wire::LIST => {
                wire::write(&mut to, &swarm.pieces).await?;
                to.finish()?;
                // Without this the stream may be cut off before the last bytes are out.
                let _ = to.stopped().await;
            }
            wire::PIECE => swarm.give(who, to, from).await?,
            wire::DONE => self.friend_has_it(id, who, &swarm),
            _ => {}
        }
        Ok(())
    }

    /// A film that is going round, if this person may have it.
    fn film_for(&self, id: &str, who: &EndpointId) -> Option<Arc<Swarm>> {
        let state = self.state();
        let swarm = state.sending.get(id).map(|s| &s.swarm).or_else(|| state.arriving.get(id).map(|a| &a.swarm))?;
        swarm.allows(who).then(|| swarm.clone())
    }

    /// Says goodbye, so that friends know at once. Films under way go on at the next start.
    pub async fn stop(&self) {
        self.leave();
        self.drop_link();
        {
            let mut state = self.state();
            state.copies.clear();
            state.automatic.take().inspect(|automatic| automatic.end());
        }
        let torrents = async {
            if let Some(torrents) = self.0.torrents.get() {
                torrents.stop().await;
            }
        };
        let friends = async {
            if let Some(endpoint) = self.0.net.get() {
                // The last words need a moment to get out.
                tokio::time::sleep(Duration::from_millis(200)).await;
                endpoint.close().await;
            }
        };
        tokio::join!(torrents, friends);
    }
}
