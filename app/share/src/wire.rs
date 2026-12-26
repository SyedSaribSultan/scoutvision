//! What travels between two computers. A stream begins with one byte that says what it is for.

use anyhow::{bail, Result};
use iroh::endpoint::{RecvStream, SendStream};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub const ALPN: &[u8] = b"scoutvision/1";
/// Raised when two versions can no longer talk to each other.
pub const VERSION: u32 = 1;

/// A stream for the room: messages both ways, for as long as the friend is there.
pub const ROOM: u8 = b'R';
/// The list of fingerprints of a film.
pub const LIST: u8 = b'L';
/// One piece of a film.
pub const PIECE: u8 = b'P';
/// "I have the whole film."
pub const DONE: u8 = b'D';

/// One part of a lighter copy.
pub const LIGHT: u8 = b'Q';
/// The text subtitles inside the film, for those who watch a lighter copy.
pub const WORDS: u8 = b'S';

/// Seconds in one part of a lighter copy.
pub const PART: f64 = 4.0;

const LARGEST: usize = 16 << 20;

/// What a friend is told about the film before anything is sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmCard {
    /// The film's id from the core, so everybody can look in their own library.
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    /// The name of the file, for the friend's library.
    pub file: String,
    pub size: u64,
    /// 0 while nobody knows, for a film from a link.
    pub duration: f64,
}

/// How long a film is, as long as nobody knows.
const USUAL: f64 = 100.0 * 60.0;

impl FilmCard {
    /// Bytes a second, on average.
    pub fn pace(&self) -> f64 {
        self.size as f64 / if self.duration > 0.0 { self.duration } else { USUAL }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Wants {
    /// The same film is in their own library.
    Nothing,
    /// To watch while it arrives.
    Watch,
    /// The whole film first.
    Film,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PersonState {
    /// Has the invite, and has not said yet how to watch.
    Choosing,
    /// The host has not said yes yet.
    Asking,
    Getting,
    Ready,
    /// The connection is lost. The seat is kept.
    Away,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    pub name: String,
    pub state: PersonState,
    pub wants: Wants,
    /// How much of the film is there, 0 to 1.
    pub have: f64,
}

/// What everybody's player should be doing. `at` is on the room's clock, in milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    /// False until the host starts the film.
    pub started: bool,
    pub playing: bool,
    pub position: f64,
    pub at: f64,
    /// Who pressed the button last.
    pub by: String,
    /// The person everybody waits for.
    pub waiting: Option<String>,
}

impl Order {
    pub fn position_at(&self, now: f64) -> f64 {
        self.position + if self.playing { ((now - self.at) / 1000.0).max(0.0) } else { 0.0 }
    }
}

/// One quality of the lighter copies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rung {
    /// 1080, 720 and so on.
    pub lines: u32,
    /// Kilobits a second at most, on average.
    pub kilobits: u32,
}

/// The lighter copies a host can make of the film, the lightest first. Empty when it cannot.
pub type Lighter = Vec<Rung>;

/// From a friend to the host.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ToHost {
    Hello { version: u32, secret: [u8; 16], name: String },
    /// `keeps`: waits for the film itself, and not only for a lighter copy.
    Choose { wants: Wants, keeps: bool },
    Have { have: f64, ready: bool },
    Ping { sent: f64 },
    Control { playing: bool, position: f64 },
    /// The player ran dry, or has enough again.
    Dry { dry: bool },
    Say { text: String },
    Bye,
}

/// From the host to a friend.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ToFriend {
    Welcome { host: String, film: FilmCard },
    Refused { why: Refusal },
    /// The host said yes. From now on pieces may be asked for.
    Admitted { subtitles: Vec<Beside>, lighter: Lighter },
    People { people: Vec<Person> },
    Order { order: Order },
    Pong { sent: f64, clock: f64 },
    Said { from: String, name: String, text: String },
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    /// The host said no.
    No,
    /// The invite is for a party that is over.
    Ended,
    Full,
    TheirVersionIsOld,
    MyVersionIsOld,
}

/// A subtitle file beside the film. Small enough to travel in one message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beside {
    pub name: String,
    pub bytes: Vec<u8>,
}

pub async fn write<T: Serialize>(stream: &mut SendStream, message: &T) -> Result<()> {
    let bytes = serde_json::to_vec(message)?;
    stream.write_all(&(bytes.len() as u32).to_le_bytes()).await?;
    stream.write_all(&bytes).await?;
    Ok(())
}

pub async fn read<T: DeserializeOwned>(stream: &mut RecvStream) -> Result<T> {
    let mut length = [0; 4];
    stream.read_exact(&mut length).await?;
    let length = u32::from_le_bytes(length) as usize;
    if length > LARGEST {
        bail!("a message is too long");
    }
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}
