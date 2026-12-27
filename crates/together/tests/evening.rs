//! Rooms over real sockets, with players made here: each keeps its own time, as a film does.

use std::net::SocketAddrV4;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sinephile_together::code::Invite;
use sinephile_together::relay;
use sinephile_together::room::{join, open, Film, Phase, Room, Screen, View, MOST_PEOPLE};
use sinephile_together::step::{Act, Deck};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout, Instant};

/// A film playing: where it was, when, and how fast it goes.
struct Tape(Mutex<Inner>);

struct Inner {
    film: Option<Film>,
    at: f64,
    when: Instant,
    paused: bool,
    speed: f64,
    stalled: bool,
}

impl Tape {
    fn new(film: Option<Film>) -> Arc<Self> {
        Arc::new(Self(Mutex::new(Inner {
            film,
            at: 0.0,
            when: Instant::now(),
            paused: true,
            speed: 1.0,
            stalled: false,
        })))
    }
    fn with<T>(&self, what: impl FnOnce(&mut Inner) -> T) -> T {
        let mut i = self.0.lock().unwrap();
        let now = Instant::now();
        if !i.paused && !i.stalled {
            i.at += (now - i.when).as_secs_f64() * i.speed;
        }
        i.when = now;
        what(&mut i)
    }
    fn at(&self) -> f64 {
        self.with(|i| i.at)
    }
    fn paused(&self) -> bool {
        self.with(|i| i.paused)
    }
}

impl Screen for Tape {
    fn deck(&self, film: &Film) -> Option<Deck> {
        self.with(|i| {
            i.film
                .as_ref()
                .is_some_and(|f| f.same(film))
                .then_some(Deck {
                    at: i.at,
                    paused: i.paused,
                    stalled: i.stalled,
                    speed: i.speed,
                })
        })
    }
    fn act(&self, act: Act) {
        self.with(|i| match act {
            Act::Pause(p) => i.paused = p,
            Act::Seek(to) => i.at = to,
            Act::Speed(s) => i.speed = s,
        })
    }
}

fn film() -> Film {
    Film {
        imdb: "tt0018455".into(),
        season: None,
        episode: None,
        title: "Sunrise".into(),
        year: Some(1927),
        length: Some(5640.0),
    }
}

async fn door() -> (TcpListener, Invite) {
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = door.local_addr().unwrap().port();
    let near = Some(SocketAddrV4::new([127, 0, 0, 1].into(), port));
    (
        door,
        Invite {
            near,
            ..Invite::new()
        },
    )
}

/// The code as the friend has it: through the text, as it really goes.
fn sent(i: &Invite) -> Invite {
    Invite::read(&i.written()).unwrap()
}

async fn until(room: &Room, what: &str, is: impl Fn(&View) -> bool) -> View {
    let mut view = room.view.clone();
    let seen = timeout(Duration::from_secs(10), view.wait_for(|v| is(v))).await;
    let seen = seen.map(|v| v.expect("a room").clone());
    seen.unwrap_or_else(|_| panic!("never {what}: {:?}", room.now()))
}

async fn soon(what: &str, is: impl Fn() -> bool) {
    for _ in 0..100 {
        if is() {
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("never {what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_comes_in_by_the_code_and_the_two_stay_together() {
    let (door, invite) = door().await;
    let (mine, theirs) = (Tape::new(Some(film())), Tape::new(None));
    let host = open(invite.clone(), door, "Alex", mine.clone());
    host.film(Some(film())).await;
    mine.with(|i| (i.at, i.paused) = (600.0, false));

    let guest = join(sent(&invite), "Sam\u{202e}", theirs.clone());
    let v = until(&guest, "in", |v| {
        v.phase == Phase::In && v.film.is_some() && v.people.len() == 2
    })
    .await;
    assert_eq!(v.film, Some(film()));
    assert_eq!(
        v.people
            .iter()
            .map(|p| (p.name.as_str(), p.watching))
            .collect::<Vec<_>>(),
        [("Alex", true), ("Sam", false)]
    );

    // They open their own copy, at its beginning, and are taken to where the film is.
    theirs.with(|i| i.film = Some(film()));
    until(&host, "both watching", |v| {
        v.people.iter().all(|p| p.watching)
    })
    .await;
    soon("together", || {
        (mine.at() - theirs.at()).abs() < 0.2 && !theirs.paused()
    })
    .await;

    // Either one pauses, and both stop. (Players are looked at five times a second: a person is slower than that.)
    sleep(Duration::from_millis(500)).await;
    theirs.with(|i| i.paused = true);
    soon("the host paused by the guest", || mine.paused()).await;
    sleep(Duration::from_millis(900)).await;
    mine.with(|i| i.paused = false);
    soon("the guest played by the host", || !theirs.paused()).await;
    sleep(Duration::from_millis(900)).await;
    // Either one goes somewhere, and both do.
    theirs.with(|i| i.at = 3000.0);
    soon("the host taken there", || {
        (2999.0..3010.0).contains(&mine.at())
    })
    .await;
    sleep(Duration::from_millis(1500)).await;
    let apart = (mine.at() - theirs.at()).abs();
    assert!(apart < 0.5, "{apart} s apart");

    // One whose film is loading is waited for, by name.
    theirs.with(|i| i.stalled = true);
    until(&host, "waiting", |v| v.waiting_for == ["Sam"]).await;
    soon("held", || mine.paused()).await;
    theirs.with(|i| i.stalled = false);
    until(&guest, "no longer waiting", |v| v.waiting_for.is_empty()).await;
    soon("on again", || !mine.paused() && !theirs.paused()).await;

    // They talk, and both read the same.
    guest.say("  is that\u{7} the tram?  ").await;
    until(&host, "heard", |v| v.said.len() == 1).await;
    host.say("it is").await;
    let v = until(&guest, "answered", |v| v.said.len() == 2).await;
    let lines: Vec<_> = v
        .said
        .iter()
        .map(|l| (l.name.as_str(), l.text.as_str(), l.mine))
        .collect();
    assert_eq!(
        lines,
        [("Sam", "is that the tram?", true), ("Alex", "it is", false)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_film_the_host_no_longer_has_open_is_followed_no_more() {
    let (door, invite) = door().await;
    let (mine, theirs) = (Tape::new(Some(film())), Tape::new(Some(film())));
    let host = open(invite.clone(), door, "Alex", mine.clone());
    host.film(Some(film())).await;
    mine.with(|i| (i.at, i.paused) = (600.0, false));
    let guest = join(sent(&invite), "Sam", theirs.clone());
    soon("together", || {
        (mine.at() - theirs.at()).abs() < 0.2 && !theirs.paused()
    })
    .await;
    // Closed at the host's, with the room still open: the guest's is their own, wherever they go in it.
    mine.with(|i| i.film = None);
    until(&guest, "alone", |v| !v.people[0].watching).await;
    theirs.with(|i| i.speed = 1.05);
    sleep(Duration::from_millis(4200)).await;
    assert_eq!(theirs.with(|i| i.speed), 1.0, "and at its own pace");
    theirs.with(|i| (i.at, i.paused) = (50.0, true));
    sleep(Duration::from_millis(1500)).await;
    assert_eq!((theirs.at(), theirs.paused()), (50.0, true));
    // Opened again, it is the room's again.
    mine.with(|i| (i.film, i.at) = (Some(film()), 900.0));
    soon("together again", || {
        (mine.at() - theirs.at()).abs() < 0.2 && !theirs.paused()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_goes_the_other_ones_film_goes_on() {
    let (door, invite) = door().await;
    let (mine, theirs, third) = (
        Tape::new(Some(film())),
        Tape::new(Some(film())),
        Tape::new(Some(film())),
    );
    let host = open(invite.clone(), door, "Alex", mine.clone());
    host.film(Some(film())).await;
    mine.with(|i| i.paused = false);
    let guest = join(sent(&invite), "Sam", theirs.clone());
    let other = join(sent(&invite), "Kim", third.clone());
    until(&host, "three", |v| {
        v.people.len() == 3 && v.people.iter().all(|p| p.watching)
    })
    .await;

    // One goes without a word, in the middle of loading: nobody is waited for, and the film goes on.
    third.with(|i| i.stalled = true);
    until(&host, "waiting", |v| v.waiting_for == ["Kim"]).await;
    drop(other);
    until(&host, "two", |v| {
        v.people.len() == 2 && v.waiting_for.is_empty()
    })
    .await;
    soon("on again", || !mine.paused() && !theirs.paused()).await;

    // The host closes it: the guest is told by whom, and keeps the film, at its own pace.
    theirs.with(|i| i.speed = 1.04);
    host.leave().await;
    let v = until(&guest, "over", |v| matches!(v.phase, Phase::Over(_))).await;
    assert_eq!(v.phase, Phase::Over("Alex closed the room.".into()));
    assert!(!theirs.paused());
    assert_eq!(theirs.with(|i| i.speed), 1.0);
    let at = theirs.at();
    sleep(Duration::from_millis(300)).await;
    assert!(theirs.at() > at + 0.2);

    // And nobody answers there any more.
    let late = join(sent(&invite), "Lee", Tape::new(None));
    let v = until(&late, "told", |v| matches!(v.phase, Phase::Over(_))).await;
    assert!(matches!(v.phase, Phase::Over(w) if w.starts_with("Nobody answers")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_breaks_is_opened_again() {
    let (door, invite) = door().await;
    let (mine, theirs) = (Tape::new(Some(film())), Tape::new(Some(film())));
    let host = open(invite.clone(), door, "Alex", mine.clone());
    host.film(Some(film())).await;
    mine.with(|i| i.paused = false);
    // Between them, a router that can be switched off.
    let router = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let through = Some(SocketAddrV4::new(
        [127, 0, 0, 1].into(),
        router.local_addr().unwrap().port(),
    ));
    let to = invite.near.unwrap();
    let (cut, was_cut) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        while let Ok((mut a, _)) = router.accept().await {
            let mut cut = was_cut.clone();
            tokio::spawn(async move {
                let mut b = TcpStream::connect(to).await.unwrap();
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut a, &mut b) => {}
                    _ = cut.wait_for(|c| *c) => {}
                }
            });
        }
    });
    let guest = join(
        Invite {
            near: through,
            ..invite
        },
        "Sam",
        theirs.clone(),
    );
    until(&guest, "in", |v| {
        v.phase == Phase::In && v.people.len() == 2
    })
    .await;
    soon("together", || {
        (mine.at() - theirs.at()).abs() < 0.3 && !theirs.paused()
    })
    .await;
    cut.send(true).unwrap();
    until(&guest, "lost", |v| v.phase == Phase::Lost).await;
    assert!(!theirs.paused(), "the film does not stop for it");
    cut.send(false).unwrap();
    until(&guest, "back", |v| v.phase == Phase::In).await;
    until(&host, "one of them, not two", |v| v.people.len() == 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_relay_brings_two_together_who_cannot_reach_each_other() {
    let at = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("localhost:{}", at.local_addr().unwrap().port());
    let running = tokio::spawn(relay::serve(at));
    let (door, _) = door().await;
    // Nothing in the code but the relay.
    let invite = Invite {
        relay: Some(address),
        ..Invite::new()
    };
    let mine = Tape::new(Some(film()));
    let host = open(invite.clone(), door, "Alex", mine.clone());
    host.film(Some(film())).await;
    until(&host, "at the relay", |v| v.relay == Some(true)).await;
    let mut in_it = Vec::new();
    for i in 1..MOST_PEOPLE {
        let g = join(sent(&invite), &format!("Guest {i}"), Tape::new(None));
        until(&g, "in", |v| v.phase == Phase::In).await;
        in_it.push(g);
    }
    // The room is full, and says so.
    let late = join(sent(&invite), "Lee", Tape::new(None));
    until(&late, "told", |v| {
        v.phase == Phase::Over("That room is full.".into())
    })
    .await;
    // Another code meets nobody there, though the relay is the same.
    let wrong = Invite {
        relay: invite.relay.clone(),
        ..Invite::new()
    };
    let lost = join(wrong, "Lee", Tape::new(None));
    until(
        &lost,
        "told",
        |v| matches!(&v.phase, Phase::Over(w) if w.starts_with("Nobody answers")),
    )
    .await;
    running.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_at_the_door_are_no_trouble() {
    let (door, invite) = door().await;
    let mine = Tape::new(Some(film()));
    let host = open(invite.clone(), door, "Alex", mine);
    host.film(Some(film())).await;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    // One that says nothing, one that says nonsense, and one with another room's code.
    let _quiet = TcpStream::connect(invite.near.unwrap()).await.unwrap();
    let mut loud = TcpStream::connect(invite.near.unwrap()).await.unwrap();
    loud.write_all(b"\x00\x30GET / HTTP/1.1\r\nHost: a.example\r\n\r\n.................")
        .await
        .unwrap();
    assert_eq!(
        loud.read(&mut [0u8; 64]).await.unwrap_or(0),
        0,
        "hung up on, without a word"
    );
    let wrong = Invite {
        near: invite.near,
        ..Invite::new()
    };
    let lost = join(wrong, "Lee", Tape::new(None));
    until(&lost, "told", |v| matches!(v.phase, Phase::Over(_))).await;
    let guest = join(sent(&invite), "Sam", Tape::new(None));
    until(&guest, "in", |v| v.phase == Phase::In).await;
    assert_eq!(host.now().people.len(), 2);
}
