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

/// How often the rooms are tidied.
const SWEEP: Duration = Duration::from_secs(30);

type Rooms = Arc<Mutex<HashMap<[u8; 32], VecDeque<Caller>>>>;
type Counts = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// One line, counted for as long as it is kept: while its host waits as much as while it is talked on.
struct Caller {
    socket: TcpStream,
    _counted: Counted,
}

struct Counted(Counts, IpAddr);

impl Counted {
    fn new(all: &Counts, who: IpAddr) -> Option<Self> {
        let mut held = all.lock().expect("callers");
        let own = held.get(&who).copied().unwrap_or(0);
        if own >= MOST_EACH || held.values().sum::<usize>() >= MOST_CALLERS {
            return None;
        }
        held.insert(who, own + 1);
        Some(Self(all.clone(), who))
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let mut held = self.0.lock().expect("callers");
        match held.get_mut(&self.1) {
            Some(n) if *n > 1 => *n -= 1,
            _ => _ = held.remove(&self.1),
        }
    }
}

/// Relay for whoever calls, until dropped.
pub async fn serve(door: TcpListener) {
    let rooms: Rooms = Arc::default();
    let callers = Counts::default();
    let mut sweep = tokio::time::interval(SWEEP);
    loop {
        let (socket, who) = tokio::select! {
            came = door.accept() => match came {
                Ok(came) => came,
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
            _ = sweep.tick() => {
                tidy(&rooms);
                continue;
            }
        };
        let Some(counted) = Counted::new(&callers, who.ip()) else {
            continue;
        };
        // One whose power went is found out too, by the sweep.
        let _ = keep_alive(&socket);
        let (rooms, caller) = (
            rooms.clone(),
            Caller {
                socket,
                _counted: counted,
            },
        );
        tokio::spawn(async move {
            if let Err(error) = meet(caller, &rooms).await {
                tracing::debug!(%error, "a caller");
            }
        });
    }
}

/// Lines whose host has gone are let go of.
fn tidy(rooms: &Rooms) {
    rooms.lock().expect("rooms").retain(|_, waiting| {
        waiting.retain(|w| !gone(&w.socket));
        !waiting.is_empty()
    });
}

/// A router forgets a line nothing is said on, and a line to nobody looks like any other until something is.
fn keep_alive(socket: &TcpStream) -> io::Result<()> {
    let alive = socket2::TcpKeepalive::new()
        .with_time(Duration::from_secs(30))
        .with_interval(Duration::from_secs(10));
    socket2::SockRef::from(socket).set_tcp_keepalive(&alive)
}

async fn meet(mut caller: Caller, rooms: &Rooms) -> io::Result<()> {
    let socket = &mut caller.socket;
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
        waiting.push_back(caller);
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
        if gone(&host.socket) || host.socket.write_all(&[HERE]).await.is_err() {
            continue;
        }
        socket.write_all(&[HERE]).await?;
        let _ = timeout(LONGEST, pass(socket, &mut host.socket)).await;
        return Ok(());
    }
}

fn gone(socket: &TcpStream) -> bool {
    !matches!(socket.try_read(&mut [0u8; 1]), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
}

async fn pass(a: &mut TcpStream, b: &mut TcpStream) {
    let _ = (a.set_nodelay(true), b.set_nodelay(true));
    let ((from_a, mut to_a), (from_b, mut to_b)) = (a.split(), b.split());
    let (mut from_a, mut from_b) = (from_a.take(MOST_BYTES), from_b.take(MOST_BYTES));
    // Either one hanging up ends it for both.
    tokio::select! {
        _ = copy(&mut from_a, &mut to_b) => {}
        _ = copy(&mut from_b, &mut to_a) => {}
    }
}

async fn call(relay: &str, role: u8, place: &[u8; 32]) -> io::Result<TcpStream> {
    let mut socket = timeout(PATIENCE, TcpStream::connect(relay)).await??;
    keep_alive(&socket)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_caller_holds_only_so_many_lines() {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = door.local_addr().unwrap().to_string();
        tokio::spawn(serve(door));
        let mut held = Vec::new();
        for i in 0..MOST_EACH {
            held.push(wait(&at, &[i as u8; 32]).await.unwrap());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        // Hung up on, where one that waits is not.
        let hung_up = |w: Waiting| timeout(Duration::from_millis(500), w.guest());
        let more = wait(&at, &[99; 32]).await.unwrap();
        assert!(matches!(hung_up(more).await, Ok(Err(_))));
        assert!(hung_up(held.pop().unwrap()).await.is_err(), "still waiting");
    }

    #[tokio::test]
    async fn a_guest_is_taken_to_a_host_who_is_there() {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = door.local_addr().unwrap().to_string();
        tokio::spawn(serve(door));
        let place = [5; 32];
        let mut held = Vec::new();
        for _ in 0..=MOST_WAITING {
            held.push(wait(&at, &place).await.unwrap());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // More than anybody needs to wait with: the oldest is let go of.
        let oldest = timeout(Duration::from_secs(1), held.remove(0).guest()).await;
        assert!(matches!(oldest, Ok(Err(_))));
        // The newest hung up without a word, and the next is the one that is met.
        drop(held.pop());
        tokio::time::sleep(Duration::from_millis(100)).await;
        let there = held.pop().unwrap();
        let met = async { tokio::join!(reach(&at, &place), there.guest()) };
        let (guest, host) = timeout(Duration::from_secs(2), met).await.expect("met");
        guest.unwrap().write_all(b"hello").await.unwrap();
        let mut heard = [0u8; 5];
        host.unwrap().read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"hello");
    }

    #[tokio::test]
    async fn what_is_kept_is_given_back_when_its_host_has_gone() {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let there = TcpStream::connect(door.local_addr().unwrap()).await;
        let (socket, who) = door.accept().await.unwrap();
        let (rooms, counts) = (Rooms::default(), Counts::default());
        let caller = Caller {
            socket,
            _counted: Counted::new(&counts, who.ip()).unwrap(),
        };
        rooms.lock().unwrap().insert([1; 32], [caller].into());
        tidy(&rooms);
        assert_eq!(rooms.lock().unwrap().len(), 1);
        drop(there);
        tokio::time::sleep(Duration::from_millis(100)).await;
        tidy(&rooms);
        assert!(rooms.lock().unwrap().is_empty() && counts.lock().unwrap().is_empty());
    }

    #[test]
    fn nobody_is_counted_twice_or_for_ever() {
        let counts = Counts::default();
        let who: IpAddr = "192.0.2.7".parse().unwrap();
        let some: Vec<_> = (0..MOST_EACH).map(|_| Counted::new(&counts, who)).collect();
        assert!(some.iter().all(Option::is_some));
        assert!(Counted::new(&counts, who).is_none());
        assert!(Counted::new(&counts, "192.0.2.8".parse().unwrap()).is_some());
        drop(some);
        assert!(counts.lock().unwrap().is_empty());
    }
}
