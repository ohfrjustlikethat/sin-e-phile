//! A room: one person who opened it, and up to seven who came in by its code.
//!
//! What goes between them is small: which film, where it is, who is there, and what they say to each other. **The film
//! never does.** Everybody plays their own copy.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch, Semaphore};
use tokio::task::JoinSet;
use tokio::time::{interval, sleep, timeout, Instant, MissedTickBehavior};

use crate::clock::Clock;
use crate::code::Invite;
use crate::link::{agree, Ear, Mouth};
use crate::relay;
use crate::step::{Act, Deck, Follower, Leader, Place, Want};

pub const MOST_PEOPLE: usize = 8;
const MAX_NAME: usize = 24;
const MAX_LINE: usize = 300;
/// Lines of talk kept, and only while the room is open.
const KEPT_LINES: usize = 200;
const LOOK: Duration = Duration::from_millis(200);
/// Nothing heard for this long: they are gone, whatever the network says.
const SILENCE: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 12 });
/// The host says where the film is every second. Not said for this long, it is not open there any more.
const STALE: f64 = 3.5;
/// A guest whose line broke tries this long to come back.
const TO_RETURN: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });
const TO_ANSWER: Duration = Duration::from_secs(6);
/// Strangers at the door at one time.
const AT_THE_DOOR: usize = 16;

/// The film a room is about, named so that every copy of the app knows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Film {
    /// IMDb's id.
    pub imdb: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub title: String,
    pub year: Option<i32>,
    /// Of the leader's copy, in seconds: another cut has another length.
    pub length: Option<f64>,
}

impl Film {
    /// The same film or episode, whatever else is said of it.
    pub fn same(&self, other: &Film) -> bool {
        let of = |f: &Film| (f.imdb.clone(), f.season, f.episode);
        of(self) == of(other)
    }

    fn sound(mut self) -> Option<Self> {
        let id = self.imdb.strip_prefix("tt")?;
        if !(5..=10).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        self.title = said(&self.title, 200);
        self.length = self.length.filter(|l| (1.0..200_000.0).contains(l));
        Some(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: u64,
    pub name: String,
    /// Has the room's film open.
    pub watching: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub name: String,
    pub text: String,
    pub mine: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Phase {
    /// Calling the room, for the first time or again.
    #[default]
    Calling,
    In,
    /// The line broke, and is being opened again.
    Lost,
    /// It is over, and why, in words.
    Over(String),
}

/// All there is to show of a room.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct View {
    pub leading: bool,
    pub phase: Phase,
    pub me: u64,
    /// Everybody, whoever opened the room first.
    pub people: Vec<Person>,
    pub film: Option<Film>,
    /// Who the film is being held for.
    pub waiting_for: Vec<String>,
    pub said: VecDeque<Line>,
    /// A follower's distance from the leader, in seconds, while both play.
    pub apart: Option<f64>,
    /// The host's relay: reached or not. None without one.
    pub relay: Option<bool>,
}

/// The player here, as a room sees it.
pub trait Screen: Send + Sync + 'static {
    /// How it is doing with this film; None when it is not this film that is open.
    fn deck(&self, film: &Film) -> Option<Deck>;
    fn act(&self, act: Act);
}

#[derive(Debug, Clone, PartialEq)]
enum Ask {
    Film(Option<Film>),
    Say(String),
    Leave,
}

/// A hand on a room. Dropped, the room is left.
pub struct Room {
    asks: mpsc::Sender<Ask>,
    pub view: watch::Receiver<View>,
}

impl Room {
    /// The host's: what everybody is to watch now.
    pub async fn film(&self, film: Option<Film>) {
        let _ = self.asks.send(Ask::Film(film)).await;
    }

    pub async fn say(&self, text: &str) {
        let text = said(text, MAX_LINE);
        if !text.is_empty() {
            let _ = self.asks.send(Ask::Say(text)).await;
        }
    }

    /// Say goodbye and go. The room's own view says when it is over.
    pub async fn leave(&self) {
        let _ = self.asks.send(Ask::Leave).await;
    }

    pub fn now(&self) -> View {
        self.view.borrow().clone()
    }
}

/// What is said on the line.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
enum Word {
    Hello {
        name: String,
    },
    Welcome {
        you: u64,
    },
    Full,
    People {
        all: Vec<Person>,
        waiting_for: Vec<String>,
    },
    Film {
        film: Option<Film>,
    },
    Place {
        place: Place,
        heard: u64,
    },
    Want {
        number: u64,
        want: Want,
    },
    Stuck {
        stuck: bool,
    },
    Watching {
        watching: bool,
    },
    Ping {
        at: f64,
    },
    Pong {
        at: f64,
        there: f64,
    },
    Say {
        name: String,
        text: String,
        yours: bool,
    },
    Bye,
}

fn said(raw: &str, max: usize) -> String {
    let odd = |c: &char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    let kept: String = raw.chars().filter(|c| !odd(c)).take(max).collect();
    kept.trim().to_string()
}

fn name(raw: &str) -> String {
    match said(raw, MAX_NAME) {
        n if n.is_empty() => "Someone".into(),
        n => n,
    }
}

fn looking() -> tokio::time::Interval {
    let mut look = interval(LOOK);
    look.set_missed_tick_behavior(MissedTickBehavior::Delay);
    look
}

fn hand(leading: bool, me: &str) -> (Room, mpsc::Receiver<Ask>, watch::Sender<View>) {
    let (asks, asked) = mpsc::channel(32);
    let (tell, view) = watch::channel(View {
        leading,
        people: vec![Person {
            id: 0,
            name: name(me),
            watching: false,
        }],
        ..View::default()
    });
    (Room { asks, view }, asked, tell)
}

/// Open a room whose code is `invite`, for whoever comes to `door` or to the invite's relay.
pub fn open(invite: Invite, door: TcpListener, me: &str, screen: Arc<dyn Screen>) -> Room {
    let (room, asked, tell) = hand(true, me);
    tell.send_modify(|v| v.phase = Phase::In);
    tokio::spawn(lead(invite, door, screen, asked, tell));
    room
}

/// Come into a room.
pub fn join(invite: Invite, me: &str, screen: Arc<dyn Screen>) -> Room {
    let (room, asked, tell) = hand(false, me);
    tokio::spawn(follow(invite, name(me), screen, asked, tell));
    room
}

// ------------------------------------------------------------------------------------------------ the one who opened it

struct Guest {
    person: Person,
    tell: mpsc::Sender<Word>,
    /// The last of their wishes that was granted.
    heard: u64,
    last: Instant,
    /// What they may still say at once: a line comes back every second.
    talk: f64,
    _line: JoinSet<()>,
}

/// Somebody who knew the code, and their name.
type Came = (String, Ear, Mouth);

async fn lead(
    invite: Invite,
    door: TcpListener,
    screen: Arc<dyn Screen>,
    mut asked: mpsc::Receiver<Ask>,
    tell: watch::Sender<View>,
) {
    let begun = Instant::now();
    let (came, mut coming) = mpsc::channel::<Came>(8);
    let (heard, mut words) = mpsc::channel::<(u64, Option<Word>)>(256);
    // Dropped with this function, and the door with them.
    let mut doors = JoinSet::new();
    doors.spawn(at_the_door(door, invite.key(), came.clone()));
    if let Some(relay) = invite.relay.clone() {
        let reached = tell.clone();
        doors.spawn(at_the_relay(relay, invite.clone(), came, reached));
    }
    let mut leader = Leader::default();
    let mut guests: BTreeMap<u64, Guest> = BTreeMap::new();
    let (mut film, mut next, mut look, mut playing) = (None::<Film>, 1u64, looking(), false);
    loop {
        let now = || begun.elapsed().as_secs_f64();
        let mut changed = false;
        tokio::select! {
            ask = asked.recv() => match ask {
                None | Some(Ask::Leave) => break,
                Some(Ask::Say(text)) => talk(&tell, &mut guests, 0, text),
                Some(Ask::Film(f)) => {
                    let f = f.and_then(Film::sound);
                    if f != film {
                        film = f.clone();
                        leader.again();
                        tell.send_modify(|v| v.film = f.clone());
                        everybody(&mut guests, &Word::Film { film: f });
                    }
                }
            },
            Some((who, mut ear, mut mouth)) = coming.recv() => {
                if guests.len() + 1 >= MOST_PEOPLE {
                    tokio::spawn(async move { let _ = timeout(TO_ANSWER, mouth.say(&Word::Full)).await; });
                    continue;
                }
                let id = next;
                next += 1;
                let (to, mut from) = mpsc::channel::<Word>(64);
                let (mut line, heard) = (JoinSet::new(), heard.clone());
                line.spawn(async move {
                    loop {
                        match ear.hear::<Word>().await {
                            Ok(None) => {}
                            Ok(word) => if heard.send((id, word)).await.is_err() { return },
                            Err(_) => { let _ = heard.send((id, None)).await; return }
                        }
                    }
                });
                line.spawn(async move {
                    while let Some(word) = from.recv().await {
                        if mouth.say(&word).await.is_err() { return }
                    }
                });
                let _ = to.try_send(Word::Welcome { you: id });
                let _ = to.try_send(Word::Film { film: film.clone() });
                let person = Person { id, name: who, watching: false };
                tracing::info!("somebody came in");
                leader.joined(id, &person.name);
                guests.insert(id, Guest { person, tell: to, heard: 0, last: Instant::now(), talk: 5.0, _line: line });
                changed = true;
            }
            Some((id, word)) = words.recv() => {
                let Some(guest) = guests.get_mut(&id) else { continue };
                guest.last = Instant::now();
                match word {
                    None | Some(Word::Bye) => {
                        guests.remove(&id);
                        leader.left(id);
                        changed = true;
                    }
                    Some(Word::Ping { at }) => { let _ = guest.tell.try_send(Word::Pong { at, there: now() }); }
                    Some(Word::Want { number, want }) if guest.person.watching => {
                        guest.heard = number;
                        let sound = !matches!(want, Want::Seek(to) if !to.is_finite());
                        if sound && film.as_ref().is_some_and(|f| screen.deck(f).is_some()) {
                            screen.act(leader.grant(now(), want));
                        }
                    }
                    Some(Word::Stuck { stuck }) => leader.stuck(now(), id, stuck && guest.person.watching),
                    Some(Word::Watching { watching }) if watching != guest.person.watching => {
                        guest.person.watching = watching;
                        if !watching { leader.stuck(now(), id, false); }
                        changed = true;
                    }
                    Some(Word::Say { text, .. }) if guest.talk >= 1.0 => {
                        guest.talk -= 1.0;
                        let text = said(&text, MAX_LINE);
                        if !text.is_empty() { talk(&tell, &mut guests, id, text); }
                    }
                    _ => {}
                }
            }
            _ = look.tick() => {
                let deck = film.as_ref().and_then(|f| screen.deck(f));
                changed |= deck.is_some() != playing;
                playing = deck.is_some();
                match deck {
                    None => leader.again(),
                    Some(deck) => {
                        let before = leader.waiting_for().len();
                        let (acts, place) = leader.look(now(), deck);
                        acts.into_iter().for_each(|a| screen.act(a));
                        changed |= leader.waiting_for().len() != before;
                        if let Some(place) = place {
                            for g in guests.values_mut() {
                                let _ = g.tell.try_send(Word::Place { place, heard: g.heard });
                            }
                        }
                    }
                }
                for g in guests.values_mut() { g.talk = (g.talk + LOOK.as_secs_f64()).min(5.0); }
                // Gone without a word, or not listening any more.
                let silent = |g: &Guest| g.last.elapsed() > SILENCE || g.tell.capacity() == 0;
                let gone: Vec<u64> = guests.iter().filter(|(_, g)| silent(g)).map(|(id, _)| *id).collect();
                for id in gone {
                    guests.remove(&id);
                    leader.left(id);
                    changed = true;
                }
            }
        }
        if changed {
            let mut all = vec![Person {
                watching: playing,
                ..tell.borrow().people[0].clone()
            }];
            all.extend(guests.values().map(|g| g.person.clone()));
            let waiting_for: Vec<String> = leader
                .waiting_for()
                .into_iter()
                .map(str::to_string)
                .collect();
            everybody(
                &mut guests,
                &Word::People {
                    all: all.clone(),
                    waiting_for: waiting_for.clone(),
                },
            );
            tell.send_modify(|v| (v.people, v.waiting_for) = (all, waiting_for));
        }
    }
    everybody(&mut guests, &Word::Bye);
    // Long enough for the goodbye to go out.
    sleep(Duration::from_millis(150)).await;
    tell.send_modify(|v| v.phase = Phase::Over("You closed the room.".into()));
}

fn everybody(guests: &mut BTreeMap<u64, Guest>, word: &Word) {
    for g in guests.values() {
        let _ = g.tell.try_send(word.clone());
    }
}

/// Somebody said something: everybody hears it, themselves too, so that all read the same talk in the same order.
fn talk(tell: &watch::Sender<View>, guests: &mut BTreeMap<u64, Guest>, id: u64, text: String) {
    let name = match guests.get(&id) {
        Some(g) => g.person.name.clone(),
        None => tell.borrow().people[0].name.clone(),
    };
    for (other, g) in guests.iter() {
        let word = Word::Say {
            name: name.clone(),
            text: text.clone(),
            yours: *other == id,
        };
        let _ = g.tell.try_send(word);
    }
    keep(
        tell,
        Line {
            name,
            text,
            mine: id == 0,
        },
    );
}

fn keep(tell: &watch::Sender<View>, line: Line) {
    tell.send_modify(|v| {
        if v.said.len() == KEPT_LINES {
            v.said.pop_front();
        }
        v.said.push_back(line);
    });
}

async fn at_the_door(door: TcpListener, key: [u8; 32], came: mpsc::Sender<Came>) {
    let room = Arc::new(Semaphore::new(AT_THE_DOOR));
    let mut callers = JoinSet::new();
    loop {
        let Ok((socket, _)) = door.accept().await else {
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        while callers.try_join_next().is_some() {}
        if let Ok(place) = room.clone().try_acquire_owned() {
            let came = came.clone();
            callers.spawn(async move {
                greet(socket, key, came).await;
                drop(place);
            });
        }
    }
}

async fn greet(socket: TcpStream, key: [u8; 32], came: mpsc::Sender<Came>) {
    let Ok((mut ear, mouth)) = agree(socket, &key, false).await else {
        tracing::info!("somebody at the door without the code");
        return;
    };
    if let Ok(Ok(Some(Word::Hello { name: n }))) = timeout(TO_ANSWER, ear.hear()).await {
        let _ = came.send((name(&n), ear, mouth)).await;
    }
}

async fn at_the_relay(
    at: String,
    invite: Invite,
    came: mpsc::Sender<Came>,
    tell: watch::Sender<View>,
) {
    let mut callers = JoinSet::new();
    let mut rest = 1;
    loop {
        while callers.try_join_next().is_some() {}
        let line = relay::wait(&at, &invite.meeting()).await;
        let reached = line.is_ok();
        tell.send_if_modified(|v| v.relay.replace(reached) != Some(reached));
        match line {
            Ok(line) => {
                if let Ok(socket) = line.guest().await {
                    rest = 1;
                    callers.spawn(greet(socket, invite.key(), came.clone()));
                    continue;
                }
            }
            Err(error) => tracing::info!(%error, "the relay is not answering"),
        }
        sleep(Duration::from_secs(rest)).await;
        rest = (rest * 2).min(60);
    }
}

// ------------------------------------------------------------------------------------------------ one who came in

/// Every way there at once, and the first that answers.
async fn call(invite: &Invite, me: &str) -> Option<(Ear, Mouth, u64)> {
    let mut ways = JoinSet::new();
    let key = invite.key();
    for at in [invite.near, invite.far].into_iter().flatten() {
        ways.spawn(async move { agree(TcpStream::connect(at).await?, &key, true).await });
    }
    if let Some(at) = invite.relay.clone() {
        let place = invite.meeting();
        ways.spawn(async move { agree(relay::reach(&at, &place).await?, &key, true).await });
    }
    let hello = Word::Hello { name: me.into() };
    let first = async {
        while let Some(way) = ways.join_next().await {
            let Ok(Ok((mut ear, mut mouth))) = way else {
                continue;
            };
            if mouth.say(&hello).await.is_err() {
                continue;
            }
            match ear.hear::<Word>().await {
                Ok(Some(Word::Welcome { you })) => return Some((ear, mouth, you)),
                Ok(Some(Word::Full)) => return Some((ear, mouth, 0)),
                _ => {}
            }
        }
        None
    };
    timeout(TO_ANSWER * 2, first).await.ok().flatten()
}

enum End {
    /// Left by the person here.
    Left,
    /// Closed by whoever opened it.
    Closed,
    Broken,
}

async fn follow(
    invite: Invite,
    me: String,
    screen: Arc<dyn Screen>,
    mut asked: mpsc::Receiver<Ask>,
    tell: watch::Sender<View>,
) {
    let over =
        |why: &str| tell.send_modify(|v| (v.phase, v.apart) = (Phase::Over(why.into()), None));
    let mut since = None::<Instant>;
    loop {
        let line = tokio::select! {
            line = call(&invite, &me) => line,
            ask = asked.recv() => match ask {
                None | Some(Ask::Leave) => return over("You left the room."),
                _ => continue,
            },
        };
        match line {
            Some((_, _, 0)) => return over("That room is full."),
            Some((ear, mouth, you)) => {
                since = None;
                tell.send_modify(|v| v.me = you);
                let host = |v: &watch::Sender<View>| {
                    let name = v.borrow().people.iter().find(|p| p.id == 0).map(|p| p.name.clone());
                    name.unwrap_or_else(|| "The host".into())
                };
                let end = inside(ear, mouth, &*screen, &mut asked, &tell).await;
                // Whatever pace it was kept at, it is the person's own again.
                if let Some(film) = tell.borrow().film.clone() {
                    if screen.deck(&film).is_some() {
                        screen.act(Act::Speed(1.0));
                    }
                }
                match end {
                    End::Left => return over("You left the room."),
                    End::Closed => return over(&format!("{} closed the room.", host(&tell))),
                    End::Broken => {}
                }
                tell.send_modify(|v| (v.phase, v.apart, v.waiting_for) = (Phase::Lost, None, Vec::new()));
                since = since.or(Some(Instant::now()));
            }
            None if since.is_none() => {
                return over("Nobody answers there. The room may be closed, or its host's router lets nobody in.")
            }
            None => {}
        }
        if since.is_some_and(|s| s.elapsed() > TO_RETURN) {
            return over("The room is not answering any more. The film is yours now.");
        }
        sleep(Duration::from_secs(1)).await;
    }
}

async fn inside(
    mut ear: Ear,
    mut mouth: Mouth,
    screen: &dyn Screen,
    asked: &mut mpsc::Receiver<Ask>,
    tell: &watch::Sender<View>,
) -> End {
    let begun = Instant::now();
    let now = || begun.elapsed().as_secs_f64();
    // Reading is never given up half-way through a word, so it has a task of its own.
    let (heard, mut words) = mpsc::channel(64);
    let mut line = JoinSet::new();
    line.spawn(async move {
        while let Ok(word) = ear.hear::<Word>().await {
            if let Some(word) = word {
                if heard.send(word).await.is_err() {
                    return;
                }
            }
        }
    });
    let (mut clock, mut follower, mut place) = (Clock::default(), Follower::default(), None);
    let (mut watching, mut stuck, mut looks, mut look) = (false, false, 0u32, looking());
    let mut last = Instant::now();
    loop {
        let mut say = Vec::new();
        tokio::select! {
            ask = asked.recv() => match ask {
                None | Some(Ask::Leave) => {
                    let _ = mouth.say(&Word::Bye).await;
                    return End::Left;
                }
                Some(Ask::Say(text)) => say.push(Word::Say { name: String::new(), text, yours: true }),
                Some(Ask::Film(_)) => {}
            },
            word = words.recv() => {
                let Some(word) = word else { return End::Broken };
                last = Instant::now();
                match word {
                    Word::Bye => return End::Closed,
                    Word::People { mut all, waiting_for } => {
                        all.truncate(MOST_PEOPLE);
                        all.iter_mut().for_each(|p| p.name = name(&p.name));
                        let waiting_for = waiting_for.iter().take(MOST_PEOPLE).map(|n| name(n)).collect();
                        // In, once it is known whose room it is.
                        tell.send_modify(|v| (v.phase, v.people, v.waiting_for) = (Phase::In, all, waiting_for));
                    }
                    Word::Film { film } => {
                        let film = film.and_then(Film::sound);
                        place = None;
                        follower.again();
                        tell.send_modify(|v| (v.film, v.apart) = (film, None));
                    }
                    Word::Place { place: p, heard } => {
                        let good = p.at.is_finite() && p.when.is_finite() && (0.1..=4.0).contains(&p.speed);
                        place = good.then_some((p, heard)).or(place);
                    }
                    Word::Pong { at, there } => clock.heard(at, now(), there),
                    Word::Say { name: n, text, yours } => {
                        keep(tell, Line { name: name(&n), text: said(&text, MAX_LINE), mine: yours });
                    }
                    _ => {}
                }
            }
            _ = look.tick() => {
                if last.elapsed() > SILENCE {
                    return End::Broken;
                }
                // Often at first, to know the time well by the time it matters.
                if looks < 10 || looks % 10 == 0 {
                    say.push(Word::Ping { at: now() });
                }
                looks += 1;
                let film = tell.borrow().film.clone();
                let deck = film.as_ref().and_then(|f| screen.deck(f));
                if deck.is_some() != watching {
                    watching = deck.is_some();
                    follower.again();
                    say.push(Word::Watching { watching });
                }
                let stalled = deck.is_some_and(|d| d.stalled);
                if stalled != stuck {
                    stuck = stalled;
                    say.push(Word::Stuck { stuck });
                }
                let mut apart = None;
                let there = clock.there(now());
                if place.zip(there).is_some_and(|((p, _), there)| there - p.when > STALE) {
                    // Nothing is followed on a guess: the film is this person's own, at its own pace.
                    place = None;
                    follower.again();
                    if deck.is_some() {
                        screen.act(Act::Speed(1.0));
                    }
                }
                if let (Some(deck), Some((place, heard)), Some(there)) = (deck, place, there) {
                    let (acts, want) = follower.look(now(), deck, there, &place, heard);
                    acts.into_iter().for_each(|a| screen.act(a));
                    say.extend(want.map(|(number, want)| Word::Want { number, want }));
                    apart = (place.playing && !deck.paused).then(|| deck.at - place.at(there));
                }
                // To a hundredth: more would be a change every time.
                let apart = apart.map(|a| (a * 100.0).round() / 100.0);
                tell.send_if_modified(|v| std::mem::replace(&mut v.apart, apart) != apart);
            }
        }
        for word in &say {
            match timeout(TO_ANSWER, mouth.say(word)).await {
                Ok(Ok(())) => {}
                _ => return End::Broken,
            }
        }
    }
}

/// What only somebody who does not keep to the rules would say, said by hand. Two apps keeping to them are in
/// `tests/evening.rs`.
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Tape(Mutex<(Deck, usize)>);

    impl Screen for Tape {
        fn deck(&self, _: &Film) -> Option<Deck> {
            Some(self.0.lock().unwrap().0)
        }
        fn act(&self, act: Act) {
            let mut t = self.0.lock().unwrap();
            t.1 += 1;
            if let Act::Pause(p) = act {
                t.0.paused = p;
            }
        }
    }

    fn tape() -> Arc<Tape> {
        let deck = Deck {
            at: 60.0,
            paused: false,
            stalled: false,
            speed: 1.0,
        };
        Arc::new(Tape(Mutex::new((deck, 0))))
    }

    fn film() -> Film {
        Film {
            imdb: "tt0000001".into(),
            season: None,
            episode: None,
            title: "The film".into(),
            year: None,
            length: None,
        }
    }

    async fn door() -> (TcpListener, Invite) {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let std::net::SocketAddr::V4(at) = door.local_addr().unwrap() else {
            unreachable!()
        };
        let near = Some(at);
        (
            door,
            Invite {
                near,
                ..Invite::new()
            },
        )
    }

    async fn until(room: &Room, what: &str, is: impl Fn(&View) -> bool) {
        let mut view = room.view.clone();
        let waited = timeout(Duration::from_secs(5), view.wait_for(|v| is(v))).await;
        assert!(waited.is_ok(), "never {what}: {:?}", room.now());
    }

    #[tokio::test]
    async fn a_guest_is_heard_within_reason() {
        let (door, invite) = door().await;
        let mine = tape();
        let host = open(invite.clone(), door, "Alex", mine.clone());
        host.film(Some(film())).await;
        let (_ear, mut mouth, _) = call(&invite, "Eve").await.unwrap();
        until(&host, "in", |v| v.people.len() == 2).await;
        // Not watching, they have no say in the film, and are not waited for.
        let pause = |number| Word::Want {
            number,
            want: Want::Pause,
        };
        mouth.say(&pause(1)).await.unwrap();
        mouth.say(&Word::Stuck { stuck: true }).await.unwrap();
        // Everything they have to say at once is not read out.
        for i in 0..40 {
            let text = format!("line {i}");
            let word = Word::Say {
                name: "Alex".into(),
                text,
                yours: false,
            };
            mouth.say(&word).await.unwrap();
        }
        until(&host, "heard", |v| v.said.len() >= 5).await;
        sleep(Duration::from_millis(1300)).await;
        let v = host.now();
        assert!((5..=7).contains(&v.said.len()), "{} lines", v.said.len());
        assert!(
            v.said.iter().all(|l| l.name == "Eve"),
            "in their own name only"
        );
        assert!(v.waiting_for.is_empty() && mine.0.lock().unwrap().1 == 0);
        // Watching, they are waited for, until they stop.
        let watching = |watching| Word::Watching { watching };
        mouth.say(&watching(true)).await.unwrap();
        mouth.say(&Word::Stuck { stuck: true }).await.unwrap();
        until(&host, "waiting", |v| v.waiting_for == ["Eve"]).await;
        mouth.say(&watching(false)).await.unwrap();
        until(&host, "on again", |v| {
            v.waiting_for.is_empty() && v.people.len() == 2
        })
        .await;
        until(&host, "gone when silent", |v| v.people.len() == 1).await;
    }

    #[tokio::test]
    async fn a_host_who_says_nothing_more_is_gone_and_not_called_for_ever() {
        let (door, invite) = door().await;
        let key = invite.key();
        let silent = tokio::spawn(async move {
            let (socket, _) = door.accept().await.unwrap();
            let (mut ear, mut mouth) = agree(socket, &key, false).await.unwrap();
            let _: Option<Word> = ear.hear().await.unwrap();
            mouth.say(&Word::Welcome { you: 1 }).await.unwrap();
            let here = Word::People {
                all: Vec::new(),
                waiting_for: Vec::new(),
            };
            mouth.say(&here).await.unwrap();
            // Still there, as a PC gone to sleep is, and with nobody at the door.
            drop(door);
            sleep(Duration::from_secs(20)).await;
            drop((ear, mouth));
        });
        let guest = join(invite, "Sam", tape());
        until(&guest, "in", |v| v.phase == Phase::In).await;
        until(&guest, "lost", |v| v.phase == Phase::Lost).await;
        until(
            &guest,
            "given up",
            |v| matches!(&v.phase, Phase::Over(w) if w.contains("not answering any more")),
        )
        .await;
        silent.abort();
    }
}
