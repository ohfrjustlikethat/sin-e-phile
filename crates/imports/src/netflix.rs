//! Netflix's viewing activity (Phase 20, Appendix F, I60): the CSV its account page downloads, two columns, `Title` and
//! `Date`. A film's title is its own; an episode's is "Show: Season 1: Episode", so the show is the part before its
//! season (or "Limited Series", "Part", "Volume", "Chapter", "Book", "Series"). No year is given, so a title is placed
//! only when its name is plainly one title (`crate::place`). The dates are written as the account's country writes
//! them, month or day first, told apart by the file itself: any first part over 12 means day first.

use std::collections::BTreeMap;

use crate::csv::Table;
use crate::{Entry, Kind};

/// Where a show's name ends in an episode's title.
const SEASON_WORDS: [&str; 7] = [
    "Season",
    "Limited Series",
    "Series",
    "Part",
    "Volume",
    "Chapter",
    "Book",
];

/// The show an episode's title belongs to, or `None` for a film.
pub fn show_of(title: &str) -> Option<&str> {
    let mut at = None;
    for word in SEASON_WORDS {
        if let Some(i) = title.find(&format!(": {word}")) {
            at = Some(at.map_or(i, |a: usize| a.min(i)));
        }
    }
    at.map(|i| title[..i].trim()).filter(|s| !s.is_empty())
}

/// "12/24/26" (or "24/12/2026") as "2026-12-24", with the order the file uses.
fn day_of(date: &str, day_first: bool) -> Option<String> {
    let mut parts = date
        .trim()
        .split(['/', '.', '-'])
        .map(|p| p.trim().parse::<i64>().ok());
    let (a, b, y) = (parts.next()??, parts.next()??, parts.next()??);
    let (m, d) = if day_first { (b, a) } else { (a, b) };
    let y = if y < 100 { 2000 + y } else { y };
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

pub fn read(table: &Table) -> Vec<Entry> {
    let dates: Vec<&str> = table
        .rows
        .iter()
        .filter_map(|r| table.get(r, "date"))
        .collect();
    let day_first = dates.iter().any(|d| {
        d.split(['/', '.', '-'])
            .next()
            .and_then(|p| p.trim().parse::<i64>().ok())
            .is_some_and(|n| n > 12)
    });
    // One entry a film or a show: a film's every viewing, a show's latest day (an episode is not the show watched).
    let mut films: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut shows: BTreeMap<String, String> = BTreeMap::new();
    for row in &table.rows {
        let (Some(title), Some(date)) = (table.get(row, "title"), table.get(row, "date")) else {
            continue;
        };
        let Some(day) = day_of(date, day_first) else {
            continue;
        };
        match show_of(title) {
            Some(show) => {
                let latest = shows.entry(show.to_string()).or_default();
                if day > *latest {
                    *latest = day;
                }
            }
            None => films.entry(title.trim().to_string()).or_default().push(day),
        }
    }
    let mut out: Vec<Entry> = films
        .into_iter()
        .map(|(title, mut days)| {
            days.sort();
            days.dedup();
            Entry {
                title,
                kind: Some(Kind::Film),
                watches: days.into_iter().map(Some).collect(),
                ..Default::default()
            }
        })
        .collect();
    out.extend(shows.into_iter().map(|(title, day)| Entry {
        title,
        kind: Some(Kind::Series),
        watches: vec![Some(day)],
        ..Default::default()
    }));
    out
}
