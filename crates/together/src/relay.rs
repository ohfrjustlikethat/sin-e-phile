//! A relay: for two homes whose routers let nobody in. It introduces two callers who name the same meeting place and
//! passes bytes between them, sealed ([`crate::link`]), until one hangs up. It keeps nothing, knows no names and needs
//! no account.
//!
//! **Nobody has to run one** (E5). It is here for somebody who has a machine that others can reach, and the address of
//! it goes in the host's settings; without one, a room is reached through the host's own router.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{copy, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

const HOST: u8 = b'H';
const GUEST: u8 = b'G';
const HERE: u8 = 1;
const NOBODY: u8 = 0;
const PATIENCE: Duration = Duration::from_secs(5);
/// One evening's talk each way is a few hundred kilobytes: this is no way to send a film.
const MOST_BYTES: u64 = 32 * 1024 * 1024;
const LONGEST: Duration = Duration::from_secs(12 * 3600);
const MOST_CALLERS: usize = 2000;
const MOST_EACH: usize = 40;
/// Lines one host keeps waiting.
const MOST_WAITING: usize = 8;

type Rooms = Arc<Mutex<HashMap<[u8; 32], VecDeque<TcpStream>>>>;

/// Relay for whoever calls, until dropped.
pub async fn serve(door: TcpListener) {
    let rooms: Rooms = Arc::default();
    let callers: Arc<Mutex<HashMap<IpAddr, usize>>> = Arc::default();
    loop {
        let Ok((socket, who)) = door.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        {
            let mut all = callers.lock().expect("callers");
            let (total, own) = (
                all.values().sum::<usize>(),
                all.entry(who.ip()).or_default(),
            );
            if total >= MOST_CALLERS || *own >= MOST_EACH {
                continue;
            }
            *own += 1;
        }
        let (rooms, callers) = (rooms.clone(), callers.clone());
        tokio::spawn(async move {
            if let Err(error) = meet(socket, &rooms).await {
                tracing::debug!(%error, "a caller");
            }
            let mut all = callers.lock().expect("callers");
            if let Some(n) = all.get_mut(&who.ip()) {
                *n -= 1;
                if *n == 0 {
                    all.remove(&who.ip());
                }
            }
        });
    }
}

async fn meet(mut socket: TcpStream, rooms: &Rooms) -> io::Result<()> {
    let (mut role, mut place) = ([0u8; 1], [0u8; 32]);
    timeout(PATIENCE, async {
        socket.read_exact(&mut role).await?;
        socket.read_exact(&mut place).await
    })
    .await??;
    if role[0] == HOST {
        let mut all = rooms.lock().expect("rooms");
        let waiting = all.entry(place).or_default();
        // The newest are kept: an older one is likelier to have died without saying so.
        if waiting.len() >= MOST_WAITING {
            waiting.pop_front();
        }
        waiting.push_back(socket);
        return Ok(());
    }
    if role[0] != GUEST {
        return Ok(());
    }
    let asked = tokio::time::Instant::now();
    loop {
        let host = {
            let mut all = rooms.lock().expect("rooms");
            let one = all.get_mut(&place).and_then(VecDeque::pop_back);
            if all.get(&place).is_some_and(VecDeque::is_empty) {
                all.remove(&place);
            }
            one
        };
        let Some(mut host) = host else {
            // The host puts another line here as soon as one is taken: that moment is worth waiting for.
            if asked.elapsed() < PATIENCE / 2 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
            return socket.write_all(&[NOBODY]).await;
        };
        // One that hung up while waiting is found out here, and the next is tried.
        if gone(&host) || host.write_all(&[HERE]).await.is_err() {
            continue;
        }
        socket.write_all(&[HERE]).await?;
        let _ = timeout(LONGEST, pass(socket, host)).await;
        return Ok(());
    }
}

fn gone(socket: &TcpStream) -> bool {
    !matches!(socket.try_read(&mut [0u8; 1]), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
}

async fn pass(a: TcpStream, b: TcpStream) {
    let _ = (a.set_nodelay(true), b.set_nodelay(true));
    let ((from_a, mut to_a), (from_b, mut to_b)) = (a.into_split(), b.into_split());
    let (mut from_a, mut from_b) = (from_a.take(MOST_BYTES), from_b.take(MOST_BYTES));
    // Either one hanging up ends it for both.
    tokio::select! {
        _ = copy(&mut from_a, &mut to_b) => {}
        _ = copy(&mut from_b, &mut to_a) => {}
    }
}

async fn call(relay: &str, role: u8, place: &[u8; 32]) -> io::Result<TcpStream> {
    let mut socket = timeout(PATIENCE, TcpStream::connect(relay)).await??;
    // A router forgets a line nothing is said on.
    let alive = socket2::TcpKeepalive::new()
        .with_time(Duration::from_secs(30))
        .with_interval(Duration::from_secs(10));
    socket2::SockRef::from(&socket).set_tcp_keepalive(&alive)?;
    let mut hello = vec![role];
    hello.extend(place);
    socket.write_all(&hello).await?;
    Ok(socket)
}

/// Wait at a relay for one guest. Returns once the relay is reached; the line it returns waits.
pub(crate) async fn wait(relay: &str, place: &[u8; 32]) -> io::Result<Waiting> {
    Ok(Waiting(call(relay, HOST, place).await?))
}

pub(crate) struct Waiting(TcpStream);

impl Waiting {
    pub(crate) async fn guest(mut self) -> io::Result<TcpStream> {
        match self.0.read_u8().await? {
            HERE => Ok(self.0),
            _ => Err(io::Error::other("the relay sent something else")),
        }
    }
}

/// Reach a host through a relay.
pub(crate) async fn reach(relay: &str, place: &[u8; 32]) -> io::Result<TcpStream> {
    let mut socket = call(relay, GUEST, place).await?;
    match timeout(PATIENCE, socket.read_u8()).await?? {
        HERE => Ok(socket),
        _ => Err(io::Error::other("nobody is waiting there")),
    }
}
