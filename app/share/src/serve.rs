//! The address inside this computer that the player reads from. A read of a piece that is not here waits for it,
//! and that piece jumps the queue.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Result};
use librqbit::ManagedTorrent;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::automatic::Automatic;
use crate::swarm::Swarm;

const PART: usize = 256 << 10;

#[derive(Clone)]
pub enum Served {
    /// The film itself. `pace` is the bytes it needs in a second.
    Film { swarm: Arc<Swarm>, pace: f64 },
    /// One file of a torrent.
    Torrent { handle: Arc<ManagedTorrent>, file: usize, size: u64 },
    /// Its lighter copies: a list of parts, and the parts.
    Parts(Arc<Automatic>),
}

#[derive(Default)]
pub struct Films(Mutex<HashMap<String, Served>>);

pub struct Address {
    port: u16,
    /// No other program on this computer can guess it.
    secret: String,
    films: Arc<Films>,
}

impl Address {
    pub async fn open() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let secret = blake3::Hash::from_bytes(rand::random()).to_hex()[..32].to_owned();
        let films = Arc::new(Films::default());
        let (to_films, to_secret) = (films.clone(), secret.clone());
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (films, secret) = (to_films.clone(), to_secret.clone());
                tokio::spawn(async move { talk(stream, &films, &secret).await });
            }
        });
        Ok(Self { port, secret, films })
    }

    /// Where the player finds this film. Its real ending helps the player to know what it is.
    pub fn of(&self, id: &str, ending: &str, served: Served) -> String {
        self.films.0.lock().unwrap().insert(id.to_owned(), served);
        format!("http://127.0.0.1:{}/{}/{id}.{ending}", self.port, self.secret)
    }

    /// The same film from another place, for a player that has it open.
    pub fn replace(&self, id: &str, served: Served) {
        if let Some(film) = self.films.0.lock().unwrap().get_mut(id) {
            *film = served;
        }
    }

    pub fn of_parts(&self, id: &str, parts: Arc<Automatic>) -> String {
        self.films.0.lock().unwrap().insert(format!("{id}-parts"), Served::Parts(parts));
        format!("http://127.0.0.1:{}/{}/{id}-parts/film.m3u8", self.port, self.secret)
    }

    pub fn close(&self, id: &str) {
        let mut films = self.films.0.lock().unwrap();
        films.remove(id);
        films.remove(&format!("{id}-parts"));
    }
}

/// Players keep one connection for many requests.
async fn talk(stream: TcpStream, films: &Films, secret: &str) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let mut stream = BufReader::new(stream);
    loop {
        let mut lines = vec![];
        loop {
            let mut line = String::new();
            if stream.read_line(&mut line).await? == 0 {
                return Ok(());
            }
            let line = line.trim_end().to_owned();
            if line.is_empty() {
                break;
            }
            lines.push(line);
            if lines.len() > 100 {
                return Err(anyhow!("too many headers"));
            }
        }
        let mut words = lines.first().ok_or_else(|| anyhow!("no request"))?.split(' ');
        let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let name = path.strip_prefix('/').and_then(|p| p.strip_prefix(secret)).and_then(|p| p.strip_prefix('/'));
        let name = name.unwrap_or("");
        let id = name.split(['.', '/']).next().unwrap_or("");
        let found = films.0.lock().unwrap().get(id).cloned().filter(|_| method == "GET" || method == "HEAD");
        let is_there = match found {
            Some(Served::Film { swarm, pace }) => Some((Body::Film(swarm, pace), "application/octet-stream")),
            Some(Served::Torrent { handle, file, size }) => Some((Body::Torrent(handle, file, size), "application/octet-stream")),
            Some(Served::Parts(parts)) => part_of(&parts, name.rsplit('/').next().unwrap_or("")).await.map(|(bytes, kind)| (Body::Part(bytes), kind)),
            None => None,
        };
        let Some((body, kind)) = is_there else {
            stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await?;
            continue;
        };
        let size = match &body {
            Body::Film(swarm, _) => swarm.pieces.size,
            Body::Torrent(_, _, size) => *size,
            Body::Part(bytes) => bytes.len() as u64,
        };
        let range = lines.iter().find_map(|line| line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("range")));
        let head = match range.map(|(_, value)| part(value, size)) {
            None => Some((0, size, format!("200 OK\r\nContent-Length: {size}"))),
            Some(Some((from, to))) => {
                let length = to - from;
                Some((from, to, format!("206 Partial Content\r\nContent-Length: {length}\r\nContent-Range: bytes {from}-{}/{size}", to - 1)))
            }
            Some(None) => None,
        };
        let Some((mut at, to, head)) = head else {
            let answer = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\n\r\n");
            stream.write_all(answer.as_bytes()).await?;
            continue;
        };
        let head = format!("HTTP/1.1 {head}\r\nAccept-Ranges: bytes\r\nContent-Type: {kind}\r\n\r\n");
        stream.write_all(head.as_bytes()).await?;
        match body {
            _ if method == "HEAD" => {}
            Body::Part(bytes) => stream.write_all(&bytes[at as usize..to as usize]).await?,
            Body::Film(swarm, pace) => send(&mut stream, &swarm, pace, at, to).await?,
            Body::Torrent(handle, file, _) => {
                let mut film = handle.stream(file).await?;
                film.seek(std::io::SeekFrom::Start(at)).await?;
                let mut bytes = vec![0; PART];
                while at < to {
                    let most = PART.min((to - at) as usize);
                    match film.read(&mut bytes[..most]).await {
                        Ok(read) if read > 0 => {
                            stream.write_all(&bytes[..read]).await?;
                            at += read as u64;
                        }
                        // The torrent went away because the film is whole. The rest comes from there.
                        _ => {
                            let whole = films.0.lock().unwrap().get(id).cloned();
                            let Some(Served::Film { swarm, pace }) = whole else { return Err(anyhow!("the torrent is gone")) };
                            send(&mut stream, &swarm, pace, at, to).await?;
                            break;
                        }
                    }
                }
            }
        }
    }
}

async fn send(stream: &mut BufReader<TcpStream>, swarm: &Arc<Swarm>, pace: f64, mut at: u64, to: u64) -> Result<()> {
    while at < to {
        swarm.watch(at, pace);
        let bytes = swarm.read(at, PART.min((to - at) as usize)).await?;
        stream.write_all(&bytes).await?;
        at += bytes.len() as u64;
    }
    Ok(())
}

enum Body {
    Film(Arc<Swarm>, f64),
    Torrent(Arc<ManagedTorrent>, usize, u64),
    Part(Vec<u8>),
}

/// `film.m3u8`, or `12.mp4` and `12.m4s` for the two halves of a part. `first.mp4` is the whole first part, a small film of its own.
async fn part_of(parts: &Automatic, name: &str) -> Option<(Vec<u8>, &'static str)> {
    if name == "film.m3u8" {
        return Some((parts.list().into_bytes(), "application/vnd.apple.mpegurl"));
    }
    if name == "first.mp4" {
        let halves = [parts.read(0, true).await.ok()?, parts.read(0, false).await.ok()?];
        return Some((halves.concat(), "video/mp4"));
    }
    let (number, ending) = name.split_once('.')?;
    let bytes = parts.read(number.parse().ok()?, ending == "mp4").await.ok()?;
    Some((bytes, "video/mp4"))
}

/// `bytes=5-9`, `bytes=5-` and `bytes=-5`, as from and up to but not including.
fn part(value: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = value.trim().strip_prefix("bytes=")?.split_once('-')?;
    if from.is_empty() {
        let last: u64 = to.parse().ok()?;
        return (last > 0).then(|| (size.saturating_sub(last), size));
    }
    let from: u64 = from.parse().ok()?;
    let to = if to.is_empty() { size } else { to.parse::<u64>().ok()?.saturating_add(1).min(size) };
    (from < to).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::part;

    #[test]
    fn ranges() {
        assert_eq!(part("bytes=0-", 10), Some((0, 10)));
        assert_eq!(part(" bytes=2-4", 10), Some((2, 5)));
        assert_eq!(part("bytes=2-99", 10), Some((2, 10)));
        assert_eq!(part("bytes=-3", 10), Some((7, 10)));
        assert_eq!(part("bytes=10-", 10), None);
        assert_eq!(part("bytes=5-4", 10), None);
        assert_eq!(part("pages=1-2", 10), None);
    }
}
