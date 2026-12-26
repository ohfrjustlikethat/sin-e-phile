//! Which of the guide's channels is which of the playlist's, and what is on.
//!
//! A list and its guide rarely agree on names. The id decides where both give one; after that a channel is found by its
//! name with everything taken off it that is not its name (`names::plain`), and not across a border: "Sport 1" of one
//! country is not "Sport 1" of another.

use std::collections::HashMap;

use crate::names;
use crate::xmltv::GuideChannel;

/// A channel of the playlist, as the matching sees it.
#[derive(Debug, Clone)]
pub struct Known {
    pub id: i64,
    pub name: String,
    pub guide_id: Option<String>,
    pub country: Option<String>,
    /// How many seconds of what it showed are worth keeping.
    pub back: i64,
}

/// Finds the playlist's channels for each of the guide's.
pub struct Matcher {
    by_id: HashMap<String, Vec<i64>>,
    by_name: HashMap<String, Vec<(i64, Option<String>)>>,
}

/// Why a guide's channel was taken for a playlist's. An id outweighs a name, whichever is met first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    Name,
    Id,
}

/// An id without the capitals services do not agree on, and without the picture some put behind it ("news.uk@HD").
fn bare(id: &str) -> String {
    id.split('@').next().unwrap_or(id).trim().to_lowercase()
}

impl Matcher {
    pub fn new(channels: &[Known]) -> Self {
        let mut by_id: HashMap<String, Vec<i64>> = HashMap::new();
        let mut by_name: HashMap<String, Vec<(i64, Option<String>)>> = HashMap::new();
        for c in channels {
            if let Some(id) = c.guide_id.as_deref() {
                by_id.entry(bare(id)).or_default().push(c.id);
            }
            let name = names::plain(&c.name);
            if !name.is_empty() {
                let entry = by_name.entry(name).or_default();
                entry.push((c.id, c.country.clone()));
            }
        }
        Self { by_id, by_name }
    }

    pub fn of(&self, guide: &GuideChannel) -> Vec<(i64, By)> {
        let mut out: Vec<(i64, By)> = Vec::new();
        for id in self.by_id.get(&bare(&guide.id)).into_iter().flatten() {
            out.push((*id, By::Id));
        }
        let border = names::country_of("", &None, &Some(guide.id.clone()));
        for name in guide.names.iter().map(|n| names::plain(n)) {
            for (id, country) in self.by_name.get(&name).into_iter().flatten() {
                let abroad = matches!((&border, country), (Some(a), Some(b)) if a != b);
                if !abroad && out.iter().all(|(have, _)| have != id) {
                    out.push((*id, By::Name));
                }
            }
        }
        out
    }
}

/// The best answer for each channel, once the whole guide has been read.
#[derive(Debug, Default)]
pub struct Matches(HashMap<i64, (By, String)>);

impl Matches {
    /// Note that the guide's `guide_id` is these channels. The first of equals stays.
    pub fn add(&mut self, guide_id: &str, found: &[(i64, By)]) {
        for (id, by) in found {
            let have = self.0.get(id).map(|(by, _)| *by);
            if have.is_none_or(|have| have < *by) {
                self.0.insert(*id, (*by, guide_id.to_owned()));
            }
        }
    }

    pub fn pairs(self) -> Vec<(i64, String)> {
        let mut out: Vec<_> = self.0.into_iter().map(|(id, (_, g))| (id, g)).collect();
        out.sort_unstable();
        out
    }
}

/// How much of a programme is over, from 0 to 1, at `now`.
pub fn gone(start: i64, stop: i64, now: i64) -> f64 {
    if stop <= start {
        return 0.0;
    }
    ((now - start) as f64 / (stop - start) as f64).clamp(0.0, 1.0)
}

/// Programmes of one channel in order, each ending where the guide says, or where the next starts when it does not say
/// or says too late. `(start, stop)` in, `(start, stop)` out; the last, if it never ends, is given an hour.
pub fn ended(times: &mut [(i64, i64)]) {
    times.sort_unstable();
    for i in 0..times.len() {
        let next = times.get(i + 1).map(|t| t.0);
        let (start, stop) = times[i];
        times[i].1 = match (stop, next) {
            (0, Some(next)) => next,
            (0, None) => start + 3600,
            (stop, Some(next)) if next > start => stop.min(next),
            (stop, _) => stop,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(id: i64, name: &str, guide_id: Option<&str>, country: Option<&str>) -> Known {
        Known {
            id,
            name: name.into(),
            guide_id: guide_id.map(str::to_owned),
            country: country.map(str::to_owned),
            back: 0,
        }
    }

    fn guide(id: &str, names: &[&str]) -> GuideChannel {
        GuideChannel {
            id: id.into(),
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            icon: None,
        }
    }

    #[test]
    fn by_id_then_by_name() {
        let m = Matcher::new(&[
            known(1, "UK: One HD", Some("One.UK@HD"), Some("GB")),
            known(2, "One FHD", None, Some("GB")),
            known(3, "Two", Some("nobody.knows"), None),
        ]);
        assert_eq!(m.of(&guide("one.uk", &["1"])), [(1, By::Id), (2, By::Name)]);
        assert_eq!(m.of(&guide("x2", &["Two HD"])), [(3, By::Name)]);
        assert_eq!(m.of(&guide("x3", &["Three"])), []);
    }

    #[test]
    fn a_name_is_not_the_same_channel_abroad() {
        let m = Matcher::new(&[
            known(1, "Sport 1", None, Some("GB")),
            known(2, "Sport 1", None, None),
        ]);
        assert_eq!(m.of(&guide("sport1.de", &["Sport 1"])), [(2, By::Name)]);
        assert_eq!(m.of(&guide("sport1", &["Sport 1"])).len(), 2);
    }

    #[test]
    fn an_id_wins_whichever_comes_first() {
        let mut all = Matches::default();
        all.add("a", &[(1, By::Name)]);
        all.add("b", &[(1, By::Id)]);
        all.add("c", &[(1, By::Name), (2, By::Name)]);
        all.add("d", &[(2, By::Name)]);
        assert_eq!(all.pairs(), [(1, "b".into()), (2, "c".into())]);
    }

    #[test]
    fn programmes_end_where_the_next_begins() {
        // The first does not say; the second says too late; the last never does.
        let mut times = [(200, 500), (0, 0), (300, 0)];
        ended(&mut times);
        assert_eq!(times, [(0, 200), (200, 300), (300, 3900)]);
        let mut twice = [(100, 200), (100, 250)];
        ended(&mut twice);
        assert_eq!(
            twice,
            [(100, 200), (100, 250)],
            "two at once are left as they are"
        );
    }

    #[test]
    fn how_much_is_over() {
        assert!((gone(100, 200, 150) - 0.5).abs() < 1e-9);
        assert_eq!(gone(100, 200, 50), 0.0);
        assert_eq!(gone(100, 200, 900), 1.0);
        assert_eq!(gone(100, 100, 100), 0.0);
    }
}
