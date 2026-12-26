//! Which of a show's episodes to fetch, and which to play when any will do (SPEC.md Appendix F, I12 and I13). Rules
//! only: what the catalogue, the library and the profile know comes in as [`RunEpisode`]s, in the order they are watched.

use sinephile_persistence::repositories::RunEpisode;

/// What a person asked to have on this PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// A whole season, by its number (`None` is the episodes without one).
    Season(Option<i64>),
    /// This many of the episodes they come to next.
    Next(usize),
}

fn coming(e: &RunEpisode) -> bool {
    matches!(
        e.download.as_deref(),
        Some("queued" | "active" | "paused" | "done")
    ) && (e.here || e.download.as_deref() != Some("done"))
}

/// The episodes to fetch, in the order they are watched. A season is its episodes not yet seen, or all of it once all of
/// it was; the next few start after the last one seen, and one whose download failed or was cancelled is left alone,
/// because nobody is there to be asked again.
pub fn to_fetch(episodes: &[RunEpisode], wanted: Wanted) -> Vec<i64> {
    let missing = |e: &&RunEpisode| !e.here && !coming(e);
    let ids = |list: Vec<&RunEpisode>| list.iter().map(|e| e.media_item_id).collect();
    match wanted {
        Wanted::Season(season) => {
            let all: Vec<&RunEpisode> = episodes
                .iter()
                .filter(|e| e.season == season && e.aired)
                .collect();
            let unseen: Vec<&RunEpisode> = all.iter().copied().filter(|e| !e.watched).collect();
            let of = if unseen.is_empty() { all } else { unseen };
            ids(of.into_iter().filter(missing).collect())
        }
        Wanted::Next(n) => {
            let run: Vec<&RunEpisode> = numbered(episodes).collect();
            let from = run.iter().rposition(|e| e.watched).map_or(0, |i| i + 1);
            let next = run[from..].iter().copied().filter(|e| e.aired).take(n);
            ids(next
                .filter(missing)
                .filter(|e| e.download.is_none() || e.download.as_deref() == Some("done"))
                .collect())
        }
    }
}

/// The episodes proper: a season and a number, and not the specials.
fn numbered(episodes: &[RunEpisode]) -> impl Iterator<Item = &RunEpisode> {
    episodes
        .iter()
        .filter(|e| e.season.is_some_and(|s| s > 0) && e.number.is_some())
}

/// The fewest episodes a show needs before any one of them will do.
const ENOUGH: usize = 8;
/// Kinds of show whose episodes stand alone.
const STAND_ALONE: [&str; 7] = [
    "Comedy",
    "Documentary",
    "Game-Show",
    "Talk-Show",
    "Reality-TV",
    "News",
    "Family",
];

/// Whether to offer a random episode: a show whose episodes stand alone, or one this person has seen all of.
pub fn any_will_do(genres: &[String], episodes: &[RunEpisode]) -> bool {
    let run: Vec<&RunEpisode> = numbered(episodes).filter(|e| e.aired).collect();
    run.len() >= ENOUGH
        && (run.iter().all(|e| e.watched)
            || genres.iter().any(|g| STAND_ALONE.contains(&g.as_str())))
}

/// One of them, `draw` (0 to 1) making the choice: never `now`, and none of the last few played, up to half the show.
/// `here` is only those on this PC: what is left when no source has the one that was drawn.
pub fn random(episodes: &[RunEpisode], now: Option<i64>, here: bool, draw: f64) -> Option<i64> {
    let mut run: Vec<&RunEpisode> = numbered(episodes)
        .filter(|e| e.aired && (e.here || !here) && Some(e.media_item_id) != now)
        .collect();
    let recent = (run.len() / 2).min(10);
    // Newest first, the never played last: the first `recent` of those played are passed over.
    run.sort_by(|a, b| b.played_at.cmp(&a.played_at));
    let played = run.iter().filter(|e| e.played_at.is_some()).count();
    let rest = &run[recent.min(played)..];
    let at = (draw.clamp(0.0, 1.0) * rest.len() as f64) as usize;
    rest.get(at.min(rest.len().checked_sub(1)?))
        .map(|e| e.media_item_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two seasons of four and a special, nothing seen, nothing here.
    fn show() -> Vec<RunEpisode> {
        let one = |id, season, number| RunEpisode {
            media_item_id: id,
            season,
            number: Some(number),
            aired: true,
            watched: false,
            played_at: None,
            here: false,
            download: None,
        };
        let mut all: Vec<RunEpisode> = (1..=2)
            .flat_map(|s| (1..=4).map(move |n| one(s * 10 + n, Some(s), n)))
            .collect();
        all.push(one(1, Some(0), 1));
        all
    }
    fn at(show: &mut [RunEpisode], id: i64) -> &mut RunEpisode {
        show.iter_mut().find(|e| e.media_item_id == id).unwrap()
    }

    #[test]
    fn a_season_is_what_is_missing_of_it() {
        let mut s = show();
        at(&mut s, 11).here = true;
        at(&mut s, 12).download = Some("active".into());
        at(&mut s, 14).aired = false;
        assert_eq!(to_fetch(&s, Wanted::Season(Some(1))), [13]);
        // Asked for by hand, a failed or a cancelled one is tried again, and one whose file is gone is fetched again.
        at(&mut s, 12).download = Some("failed".into());
        assert_eq!(to_fetch(&s, Wanted::Season(Some(1))), [12, 13]);
        at(&mut s, 12).download = Some("done".into());
        assert_eq!(to_fetch(&s, Wanted::Season(Some(1))), [12, 13]);
    }

    #[test]
    fn a_season_half_seen_is_the_other_half_and_one_all_seen_is_all_of_it() {
        let mut s = show();
        at(&mut s, 21).watched = true;
        at(&mut s, 22).watched = true;
        assert_eq!(to_fetch(&s, Wanted::Season(Some(2))), [23, 24]);
        at(&mut s, 23).watched = true;
        at(&mut s, 24).watched = true;
        assert_eq!(to_fetch(&s, Wanted::Season(Some(2))), [21, 22, 23, 24]);
    }

    #[test]
    fn the_next_few_follow_the_last_one_seen_over_the_end_of_a_season() {
        let mut s = show();
        assert_eq!(to_fetch(&s, Wanted::Next(3)), [11, 12, 13]);
        at(&mut s, 13).watched = true;
        assert_eq!(to_fetch(&s, Wanted::Next(3)), [14, 21, 22]);
        // One of the three is here already: the three are still these three.
        at(&mut s, 14).here = true;
        assert_eq!(to_fetch(&s, Wanted::Next(3)), [21, 22]);
        // Said no to, or failed: not again by itself, and nothing further on takes its place.
        at(&mut s, 21).download = Some("cancelled".into());
        assert_eq!(to_fetch(&s, Wanted::Next(3)), [22]);
        // Not out yet: it waits.
        at(&mut s, 22).aired = false;
        at(&mut s, 23).aired = false;
        at(&mut s, 24).aired = false;
        assert_eq!(to_fetch(&s, Wanted::Next(3)), Vec::<i64>::new());
        assert_eq!(to_fetch(&s, Wanted::Next(0)), Vec::<i64>::new());
    }

    #[test]
    fn a_random_episode_is_offered_where_the_order_does_not_matter() {
        let mut s = show();
        let drama = ["Drama".to_string()];
        assert!(!any_will_do(&drama, &s));
        assert!(any_will_do(&["Comedy".to_string()], &s));
        assert!(!any_will_do(&["Comedy".to_string()], &s[..5]));
        // Seen it all: any will do, a drama's too. The special is neither here nor there.
        for e in &mut s {
            e.watched = e.season != Some(0);
        }
        assert!(any_will_do(&drama, &s));
    }

    #[test]
    fn a_random_episode_is_never_this_one_nor_one_of_the_last_few() {
        let mut s = show();
        at(&mut s, 12).played_at = Some("2026-12-02 20:00:00".into());
        at(&mut s, 23).played_at = Some("2026-12-03 20:00:00".into());
        let drawn: std::collections::BTreeSet<i64> = (0..=100)
            .filter_map(|i| random(&s, Some(11), false, f64::from(i) / 100.0))
            .collect();
        assert_eq!(drawn.into_iter().collect::<Vec<_>>(), [13, 14, 21, 22, 24]);
        // All played: half of the rest, the longest ago.
        for (i, e) in s.iter_mut().enumerate() {
            e.played_at = Some(format!("2026-11-{:02} 20:00:00", i + 1));
        }
        let drawn: std::collections::BTreeSet<i64> = (0..=100)
            .filter_map(|i| random(&s, Some(11), false, f64::from(i) / 100.0))
            .collect();
        assert_eq!(drawn.into_iter().collect::<Vec<_>>(), [12, 13, 14, 21]);
        assert_eq!(random(&s[8..], None, false, 0.5), None);
        // Only those on this PC, when no source has the one drawn.
        assert_eq!(random(&s, Some(11), true, 0.5), None);
        at(&mut s, 23).here = true;
        assert_eq!(random(&s, Some(11), true, 0.5), Some(23));
        assert_eq!(random(&s, Some(23), true, 0.5), None);
    }
}
