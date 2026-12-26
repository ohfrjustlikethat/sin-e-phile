//! Learning a title's cast while it plays (SPEC.md Phase 23: "computed lazily on first play").
//!
//! The order matters more than the speed: who has a photo is asked once for everyone, then the photos are read one at a
//! time, top billing first, and what is known is saved after each, so a pause two minutes in already knows the leads.
//! Where the photos come from is the caller's ([`Photos`]): this crate has no network.
//!
//! **"Has no photo" and "did not answer" are different answers.** The first is remembered for two months. The second
//! must not be: it ends the gathering, the person stays unasked, and the next play tries again.

use std::future::Future;
use std::path::Path;

use crate::gallery::Gallery;

/// A server that did not answer, or refused for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unanswered;

/// Where a cast's photos come from, and what reads one.
pub trait Photos: Sync {
    /// Each photo of these people: whose, and its addresses, best first. Someone with none is simply absent.
    fn of(
        &self,
        people: &[i64],
    ) -> impl Future<Output = Result<Vec<(i64, Vec<String>)>, Unanswered>> + Send;

    /// One photo as numbers (`gallery::portrait`); `None` when it is not there or is no one's portrait.
    fn numbers(
        &self,
        addresses: &[String],
    ) -> impl Future<Output = Result<Option<Vec<f32>>, Unanswered>> + Send;

    /// Whether this title is still the one playing.
    fn wanted(&self) -> bool;
}

/// How a gathering ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Everyone in the cast has been asked about.
    Complete,
    /// A server did not answer: the rest at the next play.
    Unanswered,
    /// Something else is playing now.
    NotWanted,
}

/// Learn what is not yet known of `cast` (top billing first), saving into `cache` as it goes. `keyed`: the profile's
/// own TMDB key is among the sources, so those asked about without it are asked again.
pub async fn gather<P: Photos>(
    cache: &Path,
    title: i64,
    cast: &[i64],
    keyed: bool,
    photos: &P,
) -> std::io::Result<Ended> {
    let mut gallery = Gallery::open(cache, title);
    let missing = gallery.missing(cast, keyed);
    if missing.is_empty() {
        return Ok(Ended::Complete);
    }
    let Ok(listed) = photos.of(&missing).await else {
        return Ok(Ended::Unanswered);
    };
    for person in missing {
        let mut known = Vec::new();
        for (_, addresses) in listed.iter().filter(|(p, _)| *p == person) {
            if !photos.wanted() {
                return Ok(Ended::NotWanted);
            }
            match photos.numbers(addresses).await {
                Ok(Some(numbers)) => known.push(numbers),
                Ok(None) => {}
                Err(Unanswered) => return Ok(Ended::Unanswered),
            }
        }
        gallery.record(person, known, keyed);
        gallery.save(cache, title)?;
    }
    Ok(Ended::Complete)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;
    use std::pin::pin;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Waker};

    /// Runs a future whose every step is ready: nothing here waits, so no runtime is needed.
    fn now<T>(f: impl Future<Output = T>) -> T {
        match pin!(f).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(v) => v,
            Poll::Pending => panic!("a fake never waits"),
        }
    }

    /// Person 1 has two photos, 2 none, 3 one that is not a portrait, 4 one.
    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<Vec<i64>>>,
        read: Mutex<Vec<String>>,
        /// The address that is never answered.
        dead: Option<&'static str>,
        /// The title is left after this many photos.
        leaves_after: Option<usize>,
    }

    impl Photos for Fake {
        fn of(
            &self,
            people: &[i64],
        ) -> impl Future<Output = Result<Vec<(i64, Vec<String>)>, Unanswered>> + Send {
            self.asked.lock().unwrap().push(people.to_vec());
            let all = [(4, "four"), (1, "one"), (1, "one again"), (3, "a crowd")];
            ready(Ok(all
                .iter()
                .filter(|(p, _)| people.contains(p))
                .map(|(p, a)| (*p, vec![a.to_string()]))
                .collect()))
        }

        fn numbers(
            &self,
            addresses: &[String],
        ) -> impl Future<Output = Result<Option<Vec<f32>>, Unanswered>> + Send {
            let a = addresses[0].clone();
            self.read.lock().unwrap().push(a.clone());
            ready(if self.dead == Some(a.as_str()) {
                Err(Unanswered)
            } else {
                Ok((a != "a crowd").then(|| vec![1.0, 0.0]))
            })
        }

        fn wanted(&self) -> bool {
            self.leaves_after
                .is_none_or(|n| self.read.lock().unwrap().len() < n)
        }
    }

    #[test]
    fn the_cast_is_learnt_in_billing_order_and_asked_about_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fake = Fake::default();
        let ended = now(gather(dir.path(), 9, &[1, 2, 3, 4], false, &fake)).expect("io");
        assert_eq!(ended, Ended::Complete);
        assert_eq!(
            *fake.read.lock().unwrap(),
            ["one", "one again", "a crowd", "four"]
        );
        let known = Gallery::open(dir.path(), 9).known();
        assert_eq!(
            known
                .iter()
                .map(|k| (k.person, k.photos.len()))
                .collect::<Vec<_>>(),
            [(1, 2), (4, 1)]
        );
        // The next play asks nothing at all.
        now(gather(dir.path(), 9, &[1, 2, 3, 4], false, &fake)).expect("io");
        assert_eq!(fake.asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_server_that_does_not_answer_is_not_taken_for_no_photo() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fake = Fake {
            dead: Some("four"),
            ..Fake::default()
        };
        let ended = now(gather(dir.path(), 9, &[1, 2, 3, 4], false, &fake)).expect("io");
        assert_eq!(ended, Ended::Unanswered);
        let kept = Gallery::open(dir.path(), 9);
        assert_eq!(kept.known().len(), 1, "what was learnt before it is kept");
        assert_eq!(
            kept.missing(&[1, 2, 3, 4], false),
            [4],
            "and 4 is asked about again"
        );
    }

    #[test]
    fn leaving_the_film_stops_it_between_photos() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fake = Fake {
            leaves_after: Some(1),
            ..Fake::default()
        };
        let ended = now(gather(dir.path(), 9, &[1, 4], false, &fake)).expect("io");
        assert_eq!(ended, Ended::NotWanted);
        assert_eq!(fake.read.lock().unwrap().len(), 1);
        assert_eq!(
            Gallery::open(dir.path(), 9).missing(&[1, 4], false),
            [1, 4],
            "half a person's photos are not recorded as all of them"
        );
    }

    #[test]
    fn a_key_added_later_is_asked_with() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fake = Fake::default();
        now(gather(dir.path(), 9, &[1, 2], false, &fake)).expect("io");
        now(gather(dir.path(), 9, &[1, 2], true, &fake)).expect("io");
        now(gather(dir.path(), 9, &[1, 2], true, &fake)).expect("io");
        now(gather(dir.path(), 9, &[1, 2], false, &fake)).expect("io");
        assert_eq!(
            fake.asked.lock().unwrap().len(),
            2,
            "once without, once with"
        );
    }
}
