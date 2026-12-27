//! Keeping two players in step (SPEC.md Phase 27, E3): pure rules, with no clock, no network and no player of their own.
//!
//! **One player leads.** Whoever opened the room has the film's true place; everyone else follows it, and asks it for
//! what they want ("pause", "go there"). With one place there is nothing to agree about and nothing to argue over.
//!
//! **Small differences are walked off, large ones are jumped.** Behind by a fifth of a second, a follower plays a few
//! percent faster until it is not, which nobody hears (the player keeps the pitch). Past [`JUMP`] it goes there.
//!
//! **What the person does is read from their own player**, not from a button: a pause by the keyboard, by a headset or
//! by the pad all look the same from here, and all of them pause everybody.

use serde::{Deserialize, Serialize};

/// Further apart than this, a follower jumps. E3 allows half a second.
pub const JUMP: f64 = 0.45;
/// Nearer than this is together: one picture of a film is 0.04.
const TOGETHER: f64 = 0.03;
/// Walking starts here, so that it does not start and stop around one line.
const WALK: f64 = 0.08;
/// The most a film is hurried or held back.
const HURRY: f64 = 0.06;
/// After an order, how long a player is given to have carried it out before what it does is taken for the person's.
const SETTLE: f64 = 0.7;
/// The longest a film takes to get where it was sent, over a slow line.
const LANDS: f64 = 30.0;
/// Moved by more than this beyond what playing explains: somebody went there.
const LEAP: f64 = 1.0;
/// Asked and not answered: the asking is given up.
const UNANSWERED: f64 = 3.0;
/// The leader says where it is this often, and at once when something happens.
const EVERY: f64 = 1.0;
/// A follower whose film has stopped to load for this long is waited for...
const STUCK: f64 = 1.0;
/// ...but not for ever.
const PATIENCE: f64 = 45.0;

/// What a player says of itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deck {
    pub at: f64,
    pub paused: bool,
    /// Wanting to play and waiting for its file.
    pub stalled: bool,
    pub speed: f64,
}

/// What a player is told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Pause(bool),
    Seek(f64),
    Speed(f64),
}

/// The film's true place: at `at` when the leader's clock said `when`, and moving or not since.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub at: f64,
    pub when: f64,
    pub playing: bool,
    pub speed: f64,
}

impl Place {
    /// Where the film is when the leader's clock says `now`.
    pub fn at(&self, now: f64) -> f64 {
        match self.playing {
            true => self.at + (now - self.when) * self.speed,
            false => self.at,
        }
    }
}

/// What a follower asks of the leader.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Want {
    Play,
    Pause,
    Seek(f64),
}

/// What a player did since it was last looked at, that nobody here told it to.
#[derive(Default)]
struct Watch {
    last: Option<(f64, Deck)>,
    /// The last order to pause or play it was given: carried out late, it is still no person's doing.
    paused: Option<bool>,
    /// When it was last told to go somewhere.
    sent: Option<(f64, f64)>,
    /// And when to pause or play.
    told: Option<f64>,
}

impl Watch {
    fn tell(&mut self, now: f64, act: Act) -> Act {
        match act {
            Act::Pause(p) => (self.paused, self.told) = (Some(p), Some(now)),
            Act::Seek(to) => self.sent = Some((now, to)),
            Act::Speed(_) => {}
        }
        act
    }

    fn within(&self, now: f64, when: Option<f64>) -> bool {
        when.is_some_and(|w| now - w < SETTLE)
    }

    /// Whether it is now where it was last sent, for the first time.
    fn arrived(&mut self, now: f64, deck: Deck) -> bool {
        let there = self.sent.is_some_and(|(when, to)| {
            let since = now - when;
            since < LANDS
                && (to - LEAP..=to + since * deck.speed.max(1.0) + LEAP).contains(&deck.at)
        });
        if there {
            self.sent = None;
        }
        there
    }

    /// The person's own doing, if any, and what the player is doing is remembered.
    fn did(&mut self, now: f64, deck: Deck) -> Option<Want> {
        let was = self.last.replace((now, deck));
        let (then, was) = was?;
        // Between "stood still the whole time" and "played the whole time" is playing; beyond either is a leap.
        let moved = deck.at - was.at;
        let leapt = moved < -LEAP || moved > (now - then) * was.speed.max(1.0) + LEAP;
        if leapt && self.arrived(now, deck) {
            // A slow film lands where it was sent long after it was sent there.
        } else if leapt && !self.within(now, self.sent.map(|(when, _)| when)) {
            // Played or paused in the same moment, as a skip of a paused film is: that is told next, not lost.
            if was.paused != deck.paused {
                let paused = was.paused;
                self.last = Some((now, Deck { paused, ..deck }));
            }
            return Some(Want::Seek(deck.at));
        }
        if was.paused == deck.paused || self.paused == Some(deck.paused) {
            return None; // nothing, or an order carried out
        }
        self.paused = None;
        Some(if deck.paused { Want::Pause } else { Want::Play })
    }
}

/// A player that follows.
pub struct Follower {
    watch: Watch,
    /// Asked at this time and not yet answered: until it is, what the leader says is from before.
    asked: Option<(u64, f64)>,
    next: u64,
    walking: bool,
    jumped: f64,
    /// How long this player takes to go somewhere, learned from the last time: a jump aims that much ahead.
    lead: f64,
    /// The first look after a jump measures it.
    measure: bool,
}

impl Default for Follower {
    fn default() -> Self {
        Self {
            watch: Watch::default(),
            asked: None,
            next: 1,
            walking: false,
            jumped: f64::MIN,
            lead: 0.15,
            measure: false,
        }
    }
}

impl Follower {
    /// Another film, or this one opened again: nothing of before is this player's doing.
    pub fn again(&mut self) {
        let next = self.next;
        *self = Self {
            next,
            ..Self::default()
        };
    }

    /// Look at the player. `now` is this PC's clock, `there` the same moment on the leader's, `heard` the last of this
    /// follower's wishes the leader had answered when it said `place`.
    pub fn look(
        &mut self,
        now: f64,
        deck: Deck,
        there: f64,
        place: &Place,
        heard: u64,
    ) -> (Vec<Act>, Option<(u64, Want)>) {
        if let Some(want) = self.watch.did(now, deck) {
            let number = self.next;
            self.next += 1;
            self.asked = Some((number, now));
            return (Vec::new(), Some((number, want)));
        }
        if let Some((number, when)) = self.asked {
            if heard < number && now - when < UNANSWERED {
                return (Vec::new(), None);
            }
            self.asked = None;
        }
        (self.follow(now, deck, there, place), None)
    }

    fn follow(&mut self, now: f64, deck: Deck, there: f64, place: &Place) -> Vec<Act> {
        let mut out = Vec::new();
        let order = Act::Pause(!place.playing);
        // Given a moment ago and not seen yet, once is enough.
        let given =
            self.watch.within(now, self.watch.told) && self.watch.paused == Some(!place.playing);
        if deck.paused == place.playing && !given {
            out.push(self.watch.tell(now, order));
        }
        // Not playing, it is where the film stands; a film that waits for its file is left to load.
        if deck.stalled {
            return out;
        }
        let off = deck.at - place.at(there);
        let since = now - self.jumped;
        if self.measure && since > 0.6 && place.playing && !deck.paused {
            // Late by this much after aiming `lead` ahead: next time, further.
            self.lead = (self.lead - off).clamp(0.0, 3.0);
            self.measure = false;
        }
        if off.abs() > JUMP || (!place.playing && off.abs() > WALK) {
            // A second jump before the first has landed only starts it again.
            if since > 1.5 + self.lead {
                self.jumped = now;
                self.measure = place.playing;
                let ahead = if place.playing { self.lead } else { 0.0 };
                self.walking = false;
                if deck.speed != place.speed {
                    out.push(Act::Speed(place.speed));
                }
                let to = (place.at(there) + ahead).max(0.0);
                out.push(self.watch.tell(now, Act::Seek(to)));
            }
            return out;
        }
        self.walking = place.playing && off.abs() > if self.walking { TOGETHER } else { WALK };
        let speed = match self.walking {
            true => place.speed * (1.0 - (off / 3.0).clamp(-HURRY, HURRY)),
            false => place.speed,
        };
        // Told again only for a difference worth telling.
        let worth = if self.walking { 0.004 } else { 0.0005 };
        if (speed - deck.speed).abs() > worth {
            out.push(Act::Speed(speed));
        }
        out
    }
}

/// What a follower says of itself, as the leader has it.
#[derive(Debug, Clone, Default)]
struct Behind {
    name: String,
    /// Stuck since this time.
    stuck: Option<f64>,
    /// Not waited for until this time.
    excused: f64,
}

/// The player everybody follows.
pub struct Leader {
    watch: Watch,
    others: std::collections::BTreeMap<u64, Behind>,
    /// Holding the film for somebody since this time.
    holding: Option<f64>,
    said: f64,
    place: Option<Place>,
}

impl Default for Leader {
    fn default() -> Self {
        Self {
            watch: Watch::default(),
            others: Default::default(),
            holding: None,
            said: f64::MIN,
            place: None,
        }
    }
}

impl Leader {
    /// Another film, or none: nobody is waited for, and what the player did is forgotten.
    pub fn again(&mut self) {
        (self.watch, self.holding, self.place) = (Watch::default(), None, None);
        self.said = f64::MIN;
    }

    pub fn joined(&mut self, id: u64, name: &str) {
        self.others.insert(
            id,
            Behind {
                name: name.into(),
                ..Behind::default()
            },
        );
    }

    pub fn left(&mut self, id: u64) {
        self.others.remove(&id);
    }

    /// A follower's film has stopped to load, or goes on.
    pub fn stuck(&mut self, now: f64, id: u64, stuck: bool) {
        if let Some(o) = self.others.get_mut(&id) {
            o.stuck = stuck.then(|| o.stuck.unwrap_or(now));
        }
    }

    /// Who the film is being held for.
    pub fn waiting_for(&self) -> Vec<&str> {
        let held = self.others.values().filter(|o| o.stuck.is_some());
        match self.holding {
            Some(_) => held.map(|o| o.name.as_str()).collect(),
            None => Vec::new(),
        }
    }

    /// Do what somebody asked.
    pub fn grant(&mut self, now: f64, want: Want) -> Act {
        self.said = f64::MIN; // everybody hears at once
        let act = match want {
            Want::Play => {
                self.excuse(now);
                Act::Pause(false)
            }
            Want::Pause => {
                self.holding = None;
                Act::Pause(true)
            }
            Want::Seek(to) => Act::Seek(to.max(0.0)),
        };
        self.watch.tell(now, act)
    }

    /// Somebody pressed play: that is an answer to waiting.
    fn excuse(&mut self, now: f64) {
        self.holding = None;
        for o in self.others.values_mut().filter(|o| o.stuck.is_some()) {
            o.excused = now + PATIENCE;
        }
    }

    /// Look at the player: what to tell it, and what to tell everybody, when there is something to.
    pub fn look(&mut self, now: f64, deck: Deck) -> (Vec<Act>, Option<Place>) {
        let mut acts = Vec::new();
        // Played here while everybody waits: on without them. (While they wait it is paused, so it cannot be paused.)
        if self.watch.did(now, deck) == Some(Want::Play) {
            self.excuse(now);
        }
        let stuck = |o: &Behind| o.stuck.is_some_and(|s| now - s > STUCK) && now >= o.excused;
        let anyone = self.others.values().any(stuck);
        match self.holding {
            None if anyone && !deck.paused => {
                self.holding = Some(now);
                acts.push(self.watch.tell(now, Act::Pause(true)));
            }
            Some(since) => {
                let everyone_ready = self.others.values().all(|o| o.stuck.is_none());
                if everyone_ready || now - since > PATIENCE {
                    self.excuse(now);
                    acts.push(self.watch.tell(now, Act::Pause(false)));
                }
            }
            None => {}
        }
        // An order just given is already true for everybody else: they need not wait to see it done.
        let paused = acts.iter().rev().find_map(|a| match a {
            Act::Pause(p) => Some(*p),
            _ => None,
        });
        let place = Place {
            at: deck.at,
            when: now,
            playing: !paused.unwrap_or(deck.paused) && !deck.stalled,
            speed: deck.speed,
        };
        let changed = self.place.is_none_or(|p| {
            (p.playing, p.speed) != (place.playing, place.speed)
                || (p.at(now) - place.at).abs() > 0.15
        });
        let say = changed || now - self.said >= EVERY;
        if say {
            (self.said, self.place) = (now, Some(place));
        }
        (acts, say.then_some(place))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Clock;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    /// A player as it really behaves: it takes a while to go somewhere, tells its place a picture at a time, runs by its
    /// own sound card's clock, and stops when its file is late.
    struct Tape {
        at: f64,
        paused: bool,
        speed: f64,
        /// This PC's sound card against true time.
        rate: f64,
        /// Nothing moves until then: going somewhere, or loading.
        still: f64,
        loading: bool,
        slow: f64,
    }

    impl Tape {
        fn new(rate: f64, slow: f64) -> Self {
            Self {
                at: 0.0,
                paused: true,
                speed: 1.0,
                rate,
                still: 0.0,
                loading: false,
                slow,
            }
        }
        fn run(&mut self, now: f64, dt: f64) {
            self.loading &= now < self.still;
            if !self.paused && now >= self.still {
                self.at += dt * self.speed * self.rate;
            }
        }
        fn obey(&mut self, now: f64, act: Act) {
            match act {
                Act::Pause(p) => self.paused = p,
                Act::Speed(s) => self.speed = s,
                Act::Seek(to) => {
                    self.at = to;
                    self.still = now + self.slow;
                }
            }
        }
        fn deck(&self) -> Deck {
            Deck {
                at: (self.at * 24.0).floor() / 24.0,
                paused: self.paused,
                stalled: self.loading,
                speed: self.speed,
            }
        }
    }

    enum Letter {
        Place(Place, u64),
        Want(u64, Want),
        Stuck(bool),
        Ping(f64),
        Pong(f64, f64),
    }

    /// Two people, a film, and the ninety minutes. `happens` is what goes on in it, each second.
    struct Evening {
        leader: (Leader, Tape),
        follower: (Follower, Tape, Clock),
        post: Vec<(f64, bool, Letter)>,
        heard: u64,
        known: Option<(Place, u64)>,
        was_stuck: bool,
        /// When something last disturbed the film, and the furthest apart they were outside such moments.
        disturbed: f64,
        worst: f64,
        apart: f64,
    }

    /// The follower's PC clock against the leader's: hours out, and gaining.
    fn theirs(now: f64) -> f64 {
        now * 1.00005 - 9000.0
    }

    fn evening(
        seed: u64,
        seconds: f64,
        mut happens: impl FnMut(u64, f64, &mut Evening, &mut StdRng),
    ) -> Evening {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut e = Evening {
            leader: (Leader::default(), Tape::new(1.0, 0.2)),
            follower: (
                Follower::default(),
                Tape::new(1.0002, 0.35),
                Clock::default(),
            ),
            post: Vec::new(),
            heard: 0,
            known: None,
            was_stuck: false,
            disturbed: 0.0,
            worst: 0.0,
            apart: 0.0,
        };
        e.leader.0.joined(1, "Sam");
        e.leader.1.paused = false;
        let (step, mut now, mut tick) = (0.05, 0.0, 0u64);
        while now < seconds {
            now += step;
            tick += 1;
            e.leader.1.run(now, step);
            e.follower.1.run(now, step);
            if tick % 20 == 0 {
                happens(tick / 20, now, &mut e, &mut rng);
            }
            // Forty milliseconds each way, now and then many more, and not the same there as back.
            let mut delay = |out: bool| {
                let base = if out { 0.045 } else { 0.03 };
                now + base
                    + rng.random::<f64>() * 0.03
                    + if rng.random_bool(0.03) { 0.4 } else { 0.0 }
            };
            let mut post = Vec::new();
            if tick % 40 == 1 {
                post.push((delay(false), true, Letter::Ping(theirs(now))));
            }
            // Each looks at its player five times a second.
            if tick % 4 == 0 {
                let (acts, place) = e.leader.0.look(now, e.leader.1.deck());
                acts.into_iter().for_each(|a| e.leader.1.obey(now, a));
                post.extend(place.map(|p| (delay(true), false, Letter::Place(p, e.heard))));
            }
            if tick % 4 == 2 {
                let deck = e.follower.1.deck();
                if deck.stalled != e.was_stuck {
                    e.was_stuck = deck.stalled;
                    post.push((delay(false), true, Letter::Stuck(deck.stalled)));
                }
                if let (Some((place, heard)), Some(there)) =
                    (e.known, e.follower.2.there(theirs(now)))
                {
                    let (acts, want) = e.follower.0.look(theirs(now), deck, there, &place, heard);
                    acts.into_iter().for_each(|a| e.follower.1.obey(now, a));
                    post.extend(want.map(|(n, w)| (delay(false), true, Letter::Want(n, w))));
                }
            }
            e.post.extend(post);
            // In the order they were sent, as a stream brings them.
            let due = e.post.iter().take_while(|(when, ..)| *when <= now).count();
            for (_, to_leader, letter) in e.post.drain(..due).collect::<Vec<_>>() {
                match letter {
                    Letter::Place(p, heard) => e.known = Some((p, heard)),
                    Letter::Want(n, w) => {
                        e.heard = n;
                        let act = e.leader.0.grant(now, w);
                        e.leader.1.obey(now, act);
                        e.disturbed = now;
                    }
                    Letter::Stuck(s) => e.leader.0.stuck(now, 1, s),
                    Letter::Ping(t) => {
                        debug_assert!(to_leader);
                        e.post.push((now + 0.05, false, Letter::Pong(t, now)));
                    }
                    Letter::Pong(t, there) => e.follower.2.heard(t, theirs(now), there),
                }
            }
            e.apart = (e.leader.1.at - e.follower.1.at).abs();
            if e.leader.1.loading || e.follower.1.loading {
                e.disturbed = now;
            }
            if now - e.disturbed > 4.0 {
                e.worst = e.worst.max(e.apart);
            }
        }
        e
    }

    #[test]
    fn two_players_stay_within_half_a_second_for_ninety_minutes() {
        let quiet = evening(1, 5400.0, |_, _, _, _| {});
        // The two sound cards alone (0.02% apart) would have put them a second apart by the end.
        assert!(quiet.worst < 0.15, "{:.3} s apart", quiet.worst);
        assert!(
            quiet.leader.1.at > 5395.0,
            "and nobody was held up: {}",
            quiet.leader.1.at
        );
    }

    #[test]
    fn and_through_an_evening_of_pauses_skips_and_slow_loading() {
        for seed in 0..6 {
            let e = evening(seed, 5400.0, |second, now, e, rng| {
                if second % 97 != 0 {
                    return;
                }
                e.disturbed = now;
                match rng.random_range(0..6) {
                    0 => e.leader.1.paused = !e.leader.1.paused,
                    1 => e.follower.1.paused = !e.follower.1.paused,
                    2 => e.leader.1.at += 30.0,
                    3 => e.follower.1.at = (e.follower.1.at - 60.0).max(0.0),
                    n => {
                        let tape = if n == 4 {
                            &mut e.leader.1
                        } else {
                            &mut e.follower.1
                        };
                        (tape.loading, tape.still) = (true, now + rng.random_range(0.5..20.0));
                    }
                }
            });
            assert!(e.worst < 0.5, "seed {seed}: {:.3} s apart", e.worst);
            assert!(e.leader.1.at > 1000.0, "seed {seed}: the film went on");
        }
    }

    fn deck(at: f64, paused: bool) -> Deck {
        Deck {
            at,
            paused,
            stalled: false,
            speed: 1.0,
        }
    }
    fn place(at: f64, when: f64, playing: bool) -> Place {
        Place {
            at,
            when,
            playing,
            speed: 1.0,
        }
    }

    #[test]
    fn a_small_difference_is_walked_off_and_a_large_one_jumped() {
        let mut f = Follower::default();
        let p = place(100.0, 0.0, true);
        assert_eq!(f.look(0.0, deck(100.05, false), 0.0, &p, 0).0, []);
        let (acts, _) = f.look(0.2, deck(100.0, false), 0.2, &p, 0);
        assert!(
            matches!(acts[..], [Act::Speed(s)] if s > 1.05),
            "behind, so hurried: {acts:?}"
        );
        let mut f = Follower::default();
        let (acts, _) = f.look(0.0, deck(90.0, false), 0.0, &p, 0);
        assert!(
            matches!(acts[..], [Act::Seek(to)] if (100.0..100.5).contains(&to)),
            "{acts:?}"
        );
        // Asked to go there, it is left to arrive.
        assert_eq!(f.look(0.2, deck(90.0, false), 0.2, &p, 0).0, []);
    }

    #[test]
    fn what_a_follower_does_is_asked_for_and_not_undone_before_the_answer() {
        let mut f = Follower::default();
        let p = place(100.0, 0.0, true);
        f.look(1.0, deck(101.0, false), 1.0, &p, 0);
        let (acts, want) = f.look(1.2, deck(101.2, true), 1.2, &p, 0);
        assert_eq!((acts, want), (vec![], Some((1, Want::Pause))));
        // The leader's words from before it heard: the film still playing. The pause stands.
        assert_eq!(f.look(1.4, deck(101.2, true), 1.4, &p, 0), (vec![], None));
        assert_eq!(
            f.look(1.6, deck(101.2, true), 1.6, &place(101.2, 1.5, false), 1),
            (vec![], None)
        );
        // Never answered: the leader's word is what counts.
        f.look(9.0, deck(101.2, true), 9.0, &place(101.2, 1.5, false), 1);
        let (_, want) = f.look(9.2, deck(300.0, true), 9.2, &place(101.2, 1.5, false), 1);
        assert_eq!(want, Some((2, Want::Seek(300.0))));
        let (acts, _) = f.look(13.0, deck(300.0, true), 13.0, &place(101.2, 1.5, false), 1);
        assert_eq!(acts, [Act::Seek(101.2)]);
    }

    #[test]
    fn a_film_that_is_loading_is_left_to_load() {
        let mut f = Follower::default();
        let p = place(100.0, 0.0, true);
        let loading = Deck {
            stalled: true,
            ..deck(80.0, false)
        };
        assert_eq!(f.look(0.0, loading, 0.0, &p, 0), (vec![], None));
        assert!(matches!(
            f.look(0.2, deck(80.0, false), 0.2, &p, 0).0[..],
            [Act::Seek(_)]
        ));
        // And nobody runs ahead of a leader's that is.
        let mut l = Leader::default();
        let (_, said) = l.look(0.0, loading);
        assert!(!said.unwrap().playing);
    }

    #[test]
    fn a_jump_aims_ahead_by_as_long_as_the_last_one_took() {
        let mut f = Follower::default();
        let jumped =
            |acts: &[Act], to: f64| matches!(acts, [Act::Seek(s)] if (s - to).abs() < 0.02);
        let p = place(100.0, 0.0, true);
        assert!(jumped(
            &f.look(0.0, deck(20.0, false), 0.0, &p, 0).0,
            100.15
        ));
        // It took most of a second more than was allowed for, and is that far behind.
        f.look(0.8, deck(100.0, false), 0.8, &p, 0);
        let p = place(500.0, 5.0, true);
        let (acts, _) = f.look(5.0, deck(104.2, false), 5.0, &p, 0);
        assert!(jumped(&acts, 500.95), "{acts:?}");
    }

    #[test]
    fn being_sent_somewhere_long_ago_does_not_explain_a_skip_there() {
        let sent = || Watch {
            sent: Some((0.0, 100.0)),
            ..Watch::default()
        };
        let mut w = sent();
        assert!(w.arrived(20.0, deck(110.0, false)));
        assert!(!w.arrived(20.2, deck(110.2, false)), "it lands once");
        assert!(!sent().arrived(LANDS + 1.0, deck(110.0, false)));
        assert!(!sent().arrived(20.0, deck(200.0, false)));
    }

    #[test]
    fn a_skip_that_also_plays_is_both() {
        let mut f = Follower::default();
        let p = place(100.0, 0.0, false);
        f.look(1.0, deck(100.0, true), 1.0, &p, 0);
        let (_, want) = f.look(1.2, deck(110.0, false), 1.2, &p, 0);
        assert_eq!(want, Some((1, Want::Seek(110.0))));
        let (_, want) = f.look(1.4, deck(110.2, false), 1.4, &p, 0);
        assert_eq!(want, Some((2, Want::Play)));
        let (acts, want) = f.look(1.6, deck(110.4, false), 1.6, &p, 1);
        assert_eq!((acts, want), (vec![], None), "one answered, one to come");
    }

    #[test]
    fn a_pause_just_after_a_jump_is_still_the_persons() {
        let mut f = Follower::default();
        let p = place(100.0, 0.0, true);
        assert!(matches!(
            f.look(0.0, deck(20.0, false), 0.0, &p, 0).0[..],
            [Act::Seek(_)]
        ));
        assert_eq!(
            f.look(0.2, deck(100.2, false), 0.2, &p, 0).1,
            None,
            "the jump was ours"
        );
        assert_eq!(
            f.look(0.4, deck(100.3, true), 0.4, &p, 0).1,
            Some((1, Want::Pause))
        );
    }

    #[test]
    fn an_order_carried_out_late_is_nobodys_wish() {
        let mut f = Follower::default();
        assert_eq!(
            f.look(0.0, deck(5.0, false), 0.0, &place(5.0, 0.0, false), 0)
                .0,
            [Act::Pause(true)]
        );
        assert_eq!(
            f.look(0.4, deck(5.04, false), 0.4, &place(5.0, 0.0, false), 0)
                .0,
            [],
            "given once"
        );
        assert_eq!(
            f.look(1.2, deck(5.05, true), 1.2, &place(5.0, 0.0, false), 0)
                .1,
            None
        );
        // And playing again, there, is theirs.
        assert_eq!(
            f.look(1.4, deck(5.05, false), 1.4, &place(5.0, 0.0, false), 0)
                .1,
            Some((1, Want::Play))
        );
    }

    #[test]
    fn everybody_waits_for_one_whose_film_is_loading_but_not_for_ever() {
        let mut l = Leader::default();
        l.joined(1, "Sam");
        l.look(0.0, deck(50.0, false));
        l.stuck(0.1, 1, true);
        assert_eq!(
            l.look(0.5, deck(50.5, false)).0,
            [],
            "a hiccup is nobody's business"
        );
        // Said again, it is as old as it was.
        l.stuck(1.2, 1, true);
        let (acts, place) = l.look(1.3, deck(51.3, false));
        assert_eq!(
            (acts, place.unwrap().playing),
            (vec![Act::Pause(true)], false)
        );
        assert_eq!(l.waiting_for(), ["Sam"]);
        l.stuck(6.0, 1, false);
        let (acts, place) = l.look(6.1, deck(51.3, true));
        assert_eq!(
            (acts, place.unwrap().playing),
            (vec![Act::Pause(false)], true)
        );
        // Still loading after the patience is spent: on without them.
        l.stuck(10.0, 1, true);
        l.look(12.0, deck(57.0, false));
        assert_eq!(l.look(40.0, deck(57.0, true)).0, []);
        assert_eq!(l.look(58.0, deck(57.0, true)).0, [Act::Pause(false)]);
        assert_eq!(
            l.look(60.0, deck(59.0, false)).0,
            [],
            "and not stopped again at once"
        );
        // One who leaves is not waited for either.
        l.stuck(120.0, 1, true);
        l.look(122.0, deck(120.0, false));
        l.left(1);
        assert_eq!(l.look(122.2, deck(120.0, true)).0, [Act::Pause(false)]);
    }
}
