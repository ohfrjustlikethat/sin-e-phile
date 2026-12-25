//! Letterboxd's export: a `.zip` whose top level holds `watched.csv` (Date, Name, Year,
//! Letterboxd URI), `ratings.csv` (… Rating, 0.5 to 5), `diary.csv` (… Rating, Rewatch,
//! Tags, Watched Date) and `watchlist.csv`; `lists/` holds the person's lists, one file each in Letterboxd's list
//! format (Phase 20). `deleted/`, `orphaned/` and `likes/` are not the person's history and are not read.
//!
//! [`export`] writes the same files from a profile (docs/specs/sync.md, section 5): reading one back into a fresh
//! profile and writing it again gives the same bytes (E2).
//!
//! One film appears in several files. Merged per (name, year): the diary's dated watches
//! (rewatches included) when it has any, otherwise the one watch `watched.csv` logged; the
//! rating from `ratings.csv`, otherwise the diary's latest; the watchlist as listed. The
//! URI is not used: matching is by title and year.

use std::collections::BTreeMap;
use std::path::Path;

use crate::csv::Table;
use crate::{Entry, ImportError, Kind};

#[derive(Default)]
struct Film {
    title: String,
    year: Option<i64>,
    logged: Option<String>,
    diary: Vec<String>,
    rating: Option<f64>,
    diary_rating: Option<f64>,
    watched: bool,
    watchlist: bool,
    rated_on: Option<String>,
    saved_on: Option<String>,
    tags: Vec<String>,
    lists: Vec<crate::ListPlace>,
}

fn day(s: Option<&str>) -> Option<String> {
    let s = s?;
    (s.len() >= 10 && s.as_bytes()[4] == b'-').then(|| s[..10].to_string())
}

fn key(t: &Table, row: &[String]) -> Option<(String, Option<i64>)> {
    let name = t.get(row, "name")?;
    Some((
        name.to_lowercase(),
        t.get(row, "year").and_then(|y| y.parse().ok()),
    ))
}

#[derive(Clone, Copy)]
enum File {
    Watched,
    Ratings,
    Diary,
    Watchlist,
}

fn add(films: &mut BTreeMap<(String, Option<i64>), Film>, which: File, t: &Table) {
    for row in &t.rows {
        let Some(k) = key(t, row) else {
            continue;
        };
        let f = films.entry(k.clone()).or_insert_with(|| Film {
            title: t.get(row, "name").unwrap_or_default().to_string(),
            year: k.1,
            ..Default::default()
        });
        let rating = t
            .get(row, "rating")
            .and_then(|r| r.parse::<f64>().ok())
            .map(|r| r * 2.0);
        match which {
            File::Watched => {
                f.watched = true;
                f.logged = day(t.get(row, "date"));
            }
            File::Ratings => {
                // A rating alone is not a watch (Phase 20, the round trip): Letterboxd's own export lists every film
                // it counts as watched in watched.csv, so nothing real is lost.
                f.rating = rating.or(f.rating);
                f.rated_on = day(t.get(row, "date")).or(f.rated_on.take());
            }
            File::Diary => {
                f.watched = true;
                if let Some(d) = day(t.get(row, "watched date").or(t.get(row, "date"))) {
                    f.diary.push(d);
                }
                if rating.is_some() {
                    f.diary_rating = rating;
                }
                for tag in t.get(row, "tags").unwrap_or_default().split(',') {
                    let tag = tag.trim();
                    if !tag.is_empty() && !f.tags.iter().any(|x| x.eq_ignore_ascii_case(tag)) {
                        f.tags.push(tag.to_string());
                    }
                }
            }
            File::Watchlist => {
                f.watchlist = true;
                f.saved_on = day(t.get(row, "date"));
            }
        }
    }
}

fn entries(films: BTreeMap<(String, Option<i64>), Film>) -> Vec<Entry> {
    films
        .into_values()
        .map(|mut f| {
            f.diary.sort();
            f.diary.dedup();
            let watches = if !f.diary.is_empty() {
                f.diary.into_iter().map(Some).collect()
            } else if f.watched {
                vec![f.logged]
            } else {
                Vec::new()
            };
            Entry {
                title: f.title,
                year: f.year,
                kind: Some(Kind::Film),
                rating: f.rating.or(f.diary_rating),
                watches,
                watchlist: f.watchlist,
                rated_on: f.rated_on,
                saved_on: f.saved_on,
                tags: f.tags,
                lists: f.lists,
                ..Default::default()
            }
        })
        .collect()
}

pub fn read_zip(path: &Path) -> Result<Vec<Entry>, ImportError> {
    let texts = crate::zip_texts(path)?;
    // Top level only: the export nests it under no folder, or under one named for the user.
    let top = |name: &str| {
        texts.iter().find_map(|(k, v)| {
            let parts: Vec<&str> = k.split('/').collect();
            let at_top = parts.len() == 1
                || (parts.len() == 2
                    && !matches!(parts[0], "deleted" | "orphaned" | "lists" | "likes"));
            (at_top && parts.last() == Some(&name)).then_some(v.as_str())
        })
    };
    let mut films = BTreeMap::new();
    let mut any = false;
    for (name, which) in [
        ("watched.csv", File::Watched),
        ("diary.csv", File::Diary),
        ("ratings.csv", File::Ratings),
        ("watchlist.csv", File::Watchlist),
    ] {
        if let Some(t) = top(name).and_then(Table::parse) {
            add(&mut films, which, &t);
            any = true;
        }
    }
    // The person's lists, one file each under lists/.
    let mut names: Vec<&String> = texts
        .keys()
        .filter(|k| k.contains("lists/") && k.ends_with(".csv"))
        .collect();
    names.sort();
    for name in names {
        if add_list(&mut films, &texts[name]) {
            any = true;
        }
    }
    if !any {
        return Err(ImportError::Unknown(format!(
            "{}: no watched.csv, diary.csv, ratings.csv or watchlist.csv",
            path.display()
        )));
    }
    Ok(entries(films))
}

/// One list file in Letterboxd's list format: a first table naming the list (Date, Name, Tags, URL, Description), a
/// blank line, then its films (Position, Name, Year, URL, Description). Whether it held a list.
fn add_list(films: &mut BTreeMap<(String, Option<i64>), Film>, text: &str) -> bool {
    let text = text.replace("\r\n", "\n");
    let Some(head_at) = text.find("Date,Name") else {
        return false;
    };
    let rest = &text[head_at..];
    let (head, body) = rest.split_once("\n\n").unwrap_or((rest, ""));
    let Some(head) = Table::parse(head) else {
        return false;
    };
    let Some(first) = head.rows.first() else {
        return false;
    };
    let list = head
        .get(first, "name")
        .unwrap_or_default()
        .trim()
        .to_string();
    if list.is_empty() {
        return false;
    }
    let description = head
        .get(first, "description")
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(String::from);
    let Some(t) = Table::parse(body.trim_start()) else {
        return true;
    };
    for (i, row) in t.rows.iter().enumerate() {
        let Some(k) = key(&t, row) else {
            continue;
        };
        let f = films.entry(k.clone()).or_insert_with(|| Film {
            title: t.get(row, "name").unwrap_or_default().to_string(),
            year: k.1,
            ..Default::default()
        });
        f.lists.push(crate::ListPlace {
            list: list.clone(),
            description: description.clone(),
            position: t
                .get(row, "position")
                .and_then(|p| p.parse().ok())
                .unwrap_or(i as i64 + 1),
            note: t
                .get(row, "description")
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(String::from),
        });
    }
    true
}

/// One of the export's CSVs on its own, told apart by its file name.
pub fn read_one(file: &str, table: &Table) -> Vec<Entry> {
    let which = if file.contains("watchlist") {
        File::Watchlist
    } else if file.contains("rating") {
        File::Ratings
    } else if file.contains("diary") || table.has("watched date") {
        File::Diary
    } else {
        File::Watched
    };
    let mut films = BTreeMap::new();
    add(&mut films, which, table);
    entries(films)
}

/// A field as Letterboxd's CSV writes it: quoted when it holds a comma, a quote or a line break.
fn field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// A list's file name: its name in lower case, every run of other characters one hyphen.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "list".into()
    } else {
        out
    }
}

/// A profile's films as a Letterboxd export (docs/specs/sync.md, section 5): each file's path in the `.zip` and its
/// text, rows in date, then name, then year order. Films only (Letterboxd's own), and only what its format can hold.
pub async fn export(
    db: &sinephile_persistence::Db,
    profile: i64,
) -> Result<Vec<(String, String)>, sinephile_persistence::DbError> {
    use sinephile_persistence::repositories::{
        ListRef, ListRepository, MediaRepository, ProfileRepository,
    };
    use sinephile_persistence::MediaKind;
    use std::collections::{BTreeSet, HashMap};

    let profiles = ProfileRepository::new(db);
    let lists = ListRepository::new(db);
    let media = MediaRepository::new(db);
    let viewings = profiles.viewings(profile).await?;
    let ratings = profiles.ratings_stored(profile).await?;
    let watchlist = lists.entries(profile, ListRef::Watchlist).await?;
    let named = lists.lists(profile).await?;
    let mut named_entries = Vec::new();
    for l in &named {
        named_entries.push((l, lists.entries(profile, ListRef::Named(l.id)).await?));
    }
    // Name and year of every film involved; anything that is not a film is left out.
    let mut ids: BTreeSet<i64> = viewings.iter().map(|v| v.media_item_id).collect();
    ids.extend(ratings.iter().map(|r| r.0));
    ids.extend(watchlist.iter().map(|e| e.media_item_id));
    ids.extend(
        named_entries
            .iter()
            .flat_map(|(_, e)| e.iter().map(|x| x.media_item_id)),
    );
    let mut films: HashMap<i64, (String, String)> = HashMap::new();
    for id in ids {
        if let Some(m) = media.by_id(id).await? {
            if matches!(m.kind, MediaKind::Film) {
                films.insert(
                    id,
                    (
                        m.primary_title.clone(),
                        m.release_year.map(|y| y.to_string()).unwrap_or_default(),
                    ),
                );
            }
        }
    }
    let day = |s: &str| s.get(..10).unwrap_or(s).to_string();
    let name = |id: &i64| films.get(id).map(|(n, y)| (field(n), y.clone()));

    // Each film's distinct watch days, oldest first (Letterboxd keeps the day of a watch).
    let mut days: HashMap<i64, BTreeSet<String>> = HashMap::new();
    // A viewing given up part-way is not a watch: Letterboxd's diary holds what was seen.
    for v in viewings.iter().filter(|v| v.completed) {
        if films.contains_key(&v.media_item_id) {
            days.entry(v.media_item_id)
                .or_default()
                .insert(day(&v.started_at));
        }
    }
    let tags = lists
        .tags_of(profile, &days.keys().copied().collect::<Vec<_>>())
        .await?;

    let sorted = |mut rows: Vec<(String, String, String, String)>| {
        rows.sort();
        rows
    };
    let mut watched = Vec::new();
    let mut diary = Vec::new();
    for (id, ds) in &days {
        let Some((n, y)) = name(id) else { continue };
        let first = ds.iter().next().cloned().unwrap_or_default();
        watched.push((
            first.clone(),
            n.clone(),
            y.clone(),
            format!("{first},{n},{y},"),
        ));
        let t = tags
            .get(id)
            .map(|t| field(&t.join(", ")))
            .unwrap_or_default();
        for (i, d) in ds.iter().enumerate() {
            let rewatch = if i > 0 { "Yes" } else { "" };
            diary.push((
                d.clone(),
                n.clone(),
                y.clone(),
                format!("{d},{n},{y},,,{rewatch},{t},{d}"),
            ));
        }
    }
    let mut rated = Vec::new();
    for (id, halves, at) in &ratings {
        let Some((n, y)) = name(id) else { continue };
        let stars = if halves % 2 == 0 {
            format!("{}", halves / 2)
        } else {
            format!("{}.5", halves / 2)
        };
        let d = day(at);
        rated.push((
            d.clone(),
            n.clone(),
            y.clone(),
            format!("{d},{n},{y},,{stars}"),
        ));
    }
    let mut saved = Vec::new();
    for e in &watchlist {
        let Some((n, y)) = name(&e.media_item_id) else {
            continue;
        };
        let d = e.added_at.as_deref().map(day).unwrap_or_default();
        saved.push((d.clone(), n.clone(), y.clone(), format!("{d},{n},{y},")));
    }
    let lines = |head: &str, rows: Vec<(String, String, String, String)>| {
        let mut out = String::from(head);
        for r in sorted(rows) {
            out.push_str(&r.3);
            out.push('\n');
        }
        out
    };
    let mut files = vec![
        (
            "watched.csv".to_string(),
            lines("Date,Name,Year,Letterboxd URI\n", watched),
        ),
        (
            "diary.csv".to_string(),
            lines(
                "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n",
                diary,
            ),
        ),
        (
            "ratings.csv".to_string(),
            lines("Date,Name,Year,Letterboxd URI,Rating\n", rated),
        ),
        (
            "watchlist.csv".to_string(),
            lines("Date,Name,Year,Letterboxd URI\n", saved),
        ),
    ];
    for (l, entries) in named_entries {
        let mut text = format!(
            "Letterboxd list export v7\nDate,Name,Tags,URL,Description\n,{},,,{}\n\nPosition,Name,Year,URL,Description\n",
            field(&l.name),
            field(l.description.as_deref().unwrap_or_default())
        );
        let mut position = 0;
        for e in entries {
            let Some((n, y)) = name(&e.media_item_id) else {
                continue;
            };
            position += 1;
            text.push_str(&format!(
                "{position},{n},{y},,{}\n",
                field(e.note.as_deref().unwrap_or_default())
            ));
        }
        files.push((format!("lists/{}.csv", slug(&l.name)), text));
    }
    Ok(files)
}

/// Write files as a `.zip` at `path` (an export to hand to Letterboxd, or to keep).
pub fn write_zip(path: &Path, files: &[(String, String)]) -> std::io::Result<()> {
    use std::io::Write;
    let f = std::fs::File::create(path)?;
    let mut z = zip::ZipWriter::new(f);
    let opt = zip::write::SimpleFileOptions::default();
    for (name, text) in files {
        z.start_file(name.as_str(), opt)
            .map_err(std::io::Error::other)?;
        z.write_all(text.as_bytes())?;
    }
    z.finish().map_err(std::io::Error::other)?;
    Ok(())
}
