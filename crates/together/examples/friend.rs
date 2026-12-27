//! A friend to try the app with, when there is none at the other end: comes into a room by its code (or opens one) and
//! plays their own copy with the player the app ships and no window, kept in step as the app keeps its own.
//!
//! `cargo run -p sinephile-together --example friend -- join CODE film.mkv Sam` or `… -- open film.mkv tt0018455 Sam`.
//! Typed while it runs: `pause`, `play`, `seek 600`, `shut` (closes the film), `watch` (opens it), `say hello`, `leave`.
//! `VIA=127.0.0.1:9000` goes through there instead of where the code says (a proxy that is slow, say).
//! Every second: when it is (Unix milliseconds), where the film is, whether it is paused, and how far from the other.

use std::io::BufRead;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sinephile_player::{dll_path, Options, Player};
use sinephile_together::code::Invite;
use sinephile_together::room::{self, Film, Phase, Screen};
use sinephile_together::step::{Act, Deck};

struct Copy {
    player: Player,
    open: AtomicBool,
}

impl Screen for Copy {
    fn deck(&self, _: &Film) -> Option<Deck> {
        let s = self.player.state();
        (self.open.load(Ordering::SeqCst) && s.started && !s.ended).then_some(Deck {
            at: s.position?,
            paused: s.paused,
            stalled: s.stall.is_some() || s.seeking,
            speed: s.speed,
        })
    }
    fn act(&self, act: Act) {
        println!("told to {act:?}");
        let _ = match act {
            Act::Pause(p) => self.player.set_paused(p),
            Act::Seek(to) => self.player.seek_to(to),
            Act::Speed(s) => self.player.set_speed(s),
        };
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |n: usize| args.get(n).cloned().unwrap_or_default();
    let opening = arg(0) == "open";
    let path = if opening { arg(1) } else { arg(2) };
    let name = arg(3);
    let options = Options {
        wid: None,
        headless: true,
        hwdec: false,
        cache_dir: None,
        hdr_display: false,
        hdr_peak_detect: false,
    };
    let copy = Arc::new(Copy {
        player: Player::new(&dll_path(), &options).expect("libmpv"),
        open: AtomicBool::new(false),
    });
    let watch = |copy: &Copy| {
        copy.player.load(&path, None).expect("the film");
        copy.player
            .wait_loaded(Duration::from_secs(20))
            .expect("opened");
        let _ = copy.player.set_paused(false);
        copy.open.store(true, Ordering::SeqCst);
    };
    watch(&copy);
    let room = if opening {
        let door = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0));
        let door = door.await.expect("a door");
        let port = door.local_addr().expect("a port").port();
        let near = Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port));
        let invite = Invite {
            near,
            ..Invite::new()
        };
        println!("code {}", invite.written());
        let room = room::open(invite, door, &name, copy.clone());
        room.film(Some(Film {
            imdb: arg(2),
            season: None,
            episode: None,
            title: "The film".into(),
            year: None,
            length: copy.player.state().duration,
        }))
        .await;
        room
    } else {
        let mut invite = Invite::read(&arg(1)).expect("a code");
        println!("they are at {:?}", invite.near);
        if let Ok(via) = std::env::var("VIA") {
            invite.near = Some(via.parse().expect("an address"));
            invite.far = None;
        }
        room::join(invite, &name, copy.clone())
    };
    let (typed, mut asked) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = typed.send(line);
        }
    });
    let mut view = room.view.clone();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut before = String::new();
    loop {
        tokio::select! {
            Some(line) = asked.recv() => match line.split_once(' ').unwrap_or((line.trim(), "")) {
                ("pause", _) => _ = copy.player.set_paused(true),
                ("play", _) => _ = copy.player.set_paused(false),
                ("seek", to) => _ = copy.player.seek_to(to.trim().parse().unwrap_or(0.0)),
                ("shut", _) => copy.open.store(false, Ordering::SeqCst),
                ("watch", _) => watch(&copy),
                ("say", what) => room.say(what).await,
                ("leave", _) => room.leave().await,
                _ => {}
            },
            changed = view.changed() => {
                let v = view.borrow_and_update().clone();
                let people: Vec<_> = v.people.iter().map(|p| (&p.name, p.watching)).collect();
                let now = format!("{:?} {people:?} waiting for {:?}, said {:?}", v.phase, v.waiting_for, v.said.back());
                if now != before {
                    println!("{now}");
                    before = now;
                }
                if changed.is_err() || matches!(v.phase, Phase::Over(_)) {
                    return;
                }
            }
            _ = tick.tick() => {
                let s = copy.player.state();
                let when = SystemTime::now().duration_since(UNIX_EPOCH).expect("a clock").as_millis();
                println!("at {when} {:.3} {} {:?}", s.position.unwrap_or(-1.0), s.paused, view.borrow().apart);
            }
        }
    }
}
