//! Who is on screen (Phase 23): the app's own pass over captioned film stills.
//!
//! `fixtures/faces/frames.tsv` names stills on Wikimedia Commons whose captions and structured data say who is in
//! them, so **the labels are Commons' editors'**, not this project's. No picture is committed: each is fetched once into
//! the data folder's cache. For each still the harness does what the app does when the film is paused: the film's
//! billed cast from the catalogue, their portraits from Wikidata and Commons (ADR-0064), the two models, the rules.
//!
//! What is counted, per person the caption names: **right**, **missed** (nothing said), and per name said: **wrong**.
//! A portrait that is the same photograph as the still (many classic portraits are cut from trailers) is left out of
//! that still's comparison, or the harness would be matching a picture to itself.
//!
//! **Strangers**: every still is also compared with the casts of films none of its people are in. Any name said there
//! is wrong by construction, which gives thousands of chances to be wrong where the stills alone give dozens.
//!
//! `eval faces` reports the test set under the app's rules, `--wide` a larger set; `--tune` sweeps the rules over the
//! tuning set.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use sinephile_faces::matching::{identify, likeness, Known, Rules, RULES};
use sinephile_faces::{decode, Face, Faces};
use sinephile_metadata_api::portraits::PORTRAITS_PER_REQUEST;
use sinephile_metadata_api::{HttpTransport, Wikipedia};
use sinephile_persistence::model::IdSource;
use sinephile_persistence::repositories::MediaRepository;
use sinephile_persistence::Db;

use crate::error::EvalError;

const FRAMES: &str = "fixtures/faces/frames.tsv";

/// The cast members compared with, as the app takes them (`src-tauri/src/commands/faces.rs`).
const BILLED: usize = 24;

/// A captioned person's portrait more alike than this to a face in the still is taken for the same photograph. The
/// report prints how many were left out for it, and the likeliest that was kept, so the cut can be judged.
const SAME_PICTURE: f32 = 0.9;

/// Phase 23's targets: E3 (wrong names rarer than 2% of names said) and E2 (400 ms).
const WRONG_AT_MOST: f64 = 0.02;
const MOST_MS: u128 = 400;

struct Frame {
    set: String,
    file: String,
    film: i64,
    title: String,
    year: i64,
    shows: Vec<i64>,
}

fn fixture() -> Result<Vec<Frame>, EvalError> {
    let bad =
        |line: usize, why: &str| EvalError::Fixture(FRAMES.into(), format!("line {line}: {why}"));
    let text = std::fs::read_to_string(FRAMES)
        .map_err(|e| EvalError::Fixture(FRAMES.into(), e.to_string()))?;
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let cells: Vec<&str> = line.split('\t').collect();
        let [set, film, year, title, people, file] = cells[..] else {
            return Err(bad(
                i + 1,
                "six columns: set, film, year, title, people, file",
            ));
        };
        let number =
            |s: &str, prefix: &str| s.strip_prefix(prefix).and_then(|n| n.parse::<i64>().ok());
        out.push(Frame {
            set: set.into(),
            file: file.into(),
            film: number(film, "tt").ok_or_else(|| bad(i + 1, "the film is not an IMDb id"))?,
            title: title.into(),
            year: year
                .parse()
                .map_err(|_| bad(i + 1, "the year is not a number"))?,
            shows: people
                .split(',')
                .map(|p| number(p, "nm").ok_or_else(|| bad(i + 1, "a person is not an IMDb id")))
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(out)
}

/// A picture's bytes, from the harness's cache or fetched into it. `None` if it is not there.
async fn kept(
    fetcher: &sinephile_artwork::portraits::Fetcher,
    dir: &Path,
    name: &str,
    urls: &[String],
) -> Option<Vec<u8>> {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(safe);
    if let Ok(bytes) = std::fs::read(&path) {
        return (!bytes.is_empty()).then_some(bytes);
    }
    // Not answered is not "not there": nothing is remembered, and another run asks again.
    let Ok(bytes) = fetcher.picture(urls).await else {
        println!("  not answered: {name}");
        return None;
    };
    // An empty file remembers "not there", so a second run asks nothing.
    let _ = std::fs::write(&path, bytes.as_deref().unwrap_or(&[]));
    bytes
}

struct Looked {
    frame: usize,
    faces: Vec<Face>,
    ms: u128,
}

pub async fn run(
    data_dir: &Path,
    set: &str,
    report: bool,
    models: Option<&Path>,
) -> Result<bool, EvalError> {
    let frames: Vec<Frame> = fixture()?.into_iter().filter(|f| f.set == set).collect();
    let db = Db::open_in(data_dir).await?;
    let cache = data_dir.join("cache").join("eval-faces");
    let made = |p: PathBuf| -> Result<PathBuf, EvalError> {
        std::fs::create_dir_all(&p).map_err(|source| EvalError::Io {
            path: p.display().to_string(),
            source,
        })?;
        Ok(p)
    };
    let (stills, portraits) = (made(cache.join("stills"))?, made(cache.join("portraits"))?);
    let fetcher = sinephile_artwork::portraits::Fetcher::new();
    let dir = models.map_or_else(|| sinephile_faces::dir_in(data_dir), Path::to_path_buf);
    let mut faces = Faces::load(&dir).map_err(|e| EvalError::Missing(e.to_string()))?;

    // Each film's billed cast, as the pause screen lists it.
    let media = MediaRepository::new(&db);
    let mut casts: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for f in &frames {
        if casts.contains_key(&f.film) {
            continue;
        }
        let id = media
            .by_external_id(IdSource::Imdb, &format!("tt{:07}", f.film))
            .await?
            .ok_or_else(|| {
                EvalError::Fixture(
                    FRAMES.into(),
                    format!("tt{:07} is not in the catalogue", f.film),
                )
            })?
            .id;
        let mut cast = Vec::new();
        for c in media
            .credits(id, 60)
            .await?
            .into_iter()
            .filter(|c| c.role == "actor")
        {
            if !cast.contains(&c.person_id) {
                cast.push(c.person_id);
            }
        }
        cast.truncate(BILLED);
        casts.insert(f.film, cast);
    }

    // Their portraits: asked of Wikidata once, kept in the cache.
    let everyone: Vec<i64> = casts
        .values()
        .flatten()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let known = portraits_of(&everyone, &fetcher, &portraits, &mut faces).await?;
    let with = |cast: &[i64]| cast.iter().filter(|p| known.contains_key(p)).count();
    println!(
        "faces: {} stills of {} films, {} to {}; {} of {} billed cast have a portrait",
        frames.len(),
        casts.len(),
        frames.iter().map(|f| f.year).min().unwrap_or(0),
        frames.iter().map(|f| f.year).max().unwrap_or(0),
        with(&everyone),
        everyone.len()
    );

    // The pass over each still, timed as the app runs it: decode, find, compare.
    let mut looked = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        let urls = sinephile_metadata_api::portraits::commons_urls(&f.file, 1280);
        let Some(bytes) = kept(&fetcher, &stills, &f.file, &urls).await else {
            println!("  not fetched: {}", f.file);
            continue;
        };
        let at = Instant::now();
        let picture =
            decode(&bytes).map_err(|e| EvalError::Fixture(f.file.clone(), e.to_string()))?;
        let found = faces
            .look(&picture, None)
            .map_err(|e| EvalError::Fixture(f.file.clone(), e.to_string()))?;
        looked.push(Looked {
            frame: i,
            faces: found,
            ms: at.elapsed().as_millis(),
        });
    }

    let compared = Compared {
        frames: &frames,
        casts: &casts,
        known: &known,
        looked: &looked,
    };
    if set == "tune" {
        if report {
            compared.score(&RULES, true);
        }
        println!("  at least  lead   right  missed  wrong   strangers named");
        for at_least in [0.30, 0.33, 0.36, 0.38, 0.40, 0.42, 0.45, 0.50] {
            for lead in [0.0, 0.05, 0.08, 0.12] {
                let rules = Rules {
                    at_least,
                    lead,
                    ..RULES
                };
                let t = compared.score(&rules, false);
                println!(
                    "  {at_least:.2}      {lead:.2}   {:>4}   {:>4}   {:>4}    {} of {} ({:.2}%)",
                    t.right,
                    t.missed,
                    t.wrong,
                    t.strangers,
                    t.chances,
                    100.0 * t.strangers as f64 / t.chances.max(1) as f64
                );
            }
        }
        return Ok(true);
    }
    let t = compared.score(&RULES, report);
    let (left_out, nearest) = compared.same_pictures();
    println!(
        "  {left_out} portraits left out as the still itself; the likeliest kept reaches {nearest:.2}"
    );
    let mut times: Vec<u128> = looked.iter().map(|l| l.ms).collect();
    times.sort_unstable();
    let said = t.right + t.wrong;
    let wrong_share = t.wrong as f64 / said.max(1) as f64;
    let slowest = times.last().copied().unwrap_or(0);
    println!(
        "  {} people captioned: {} named right, {} not named, {} names wrong ({:.1}% of names said)",
        t.right + t.missed,
        t.right,
        t.missed,
        t.wrong,
        100.0 * wrong_share
    );
    println!(
        "  of those not named: {} have no portrait, {} were not found in the still",
        t.no_portrait, t.no_face
    );
    println!(
        "  strangers: {} of {} faces compared with another film's cast were given a name ({:.3}%)",
        t.strangers,
        t.chances,
        100.0 * t.strangers as f64 / t.chances.max(1) as f64
    );
    println!(
        "  the pass: median {} ms, slowest {} ms",
        times.get(times.len() / 2).copied().unwrap_or(0),
        slowest
    );
    let met = wrong_share < WRONG_AT_MOST && slowest < MOST_MS && said > 0;
    println!("  {}", if met { "PASS" } else { "FAIL" });
    Ok(met)
}

/// Each person's portraits as numbers. A portrait with no face in it, or with several, says nothing certain and is
/// left out, as the app leaves it out.
async fn portraits_of(
    people: &[i64],
    fetcher: &sinephile_artwork::portraits::Fetcher,
    dir: &Path,
    faces: &mut Faces,
) -> Result<HashMap<i64, Vec<Vec<f32>>>, EvalError> {
    let list = dir.join("list.json");
    let mut asked: BTreeMap<i64, Vec<(String, Vec<String>)>> = std::fs::read(&list)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let missing: Vec<i64> = people
        .iter()
        .copied()
        .filter(|p| !asked.contains_key(p))
        .collect();
    let transport = HttpTransport::new();
    let wiki = Wikipedia::new(&transport).await;
    for chunk in missing.chunks(PORTRAITS_PER_REQUEST) {
        let found = wiki
            .portraits_for(chunk)
            .await
            .map_err(|e| EvalError::Missing(format!("Wikidata: {e}")))?;
        for p in chunk {
            asked.insert(*p, Vec::new());
        }
        for p in found {
            asked.entry(p.person).or_default().push((p.file, p.urls));
        }
        let _ = std::fs::write(&list, serde_json::to_vec(&asked).unwrap_or_default());
    }
    let mut out = HashMap::new();
    for person in people {
        let mut photos = Vec::new();
        for (file, urls) in asked.get(person).into_iter().flatten() {
            let Some(bytes) = kept(fetcher, dir, file, urls).await else {
                continue;
            };
            if let Some(numbers) = sinephile_faces::gallery::portrait(faces, &bytes) {
                photos.push(numbers);
            }
        }
        if !photos.is_empty() {
            out.insert(*person, photos);
        }
    }
    Ok(out)
}

#[derive(Default)]
struct Tally {
    right: usize,
    missed: usize,
    wrong: usize,
    no_portrait: usize,
    no_face: usize,
    strangers: usize,
    chances: usize,
}

struct Compared<'a> {
    frames: &'a [Frame],
    casts: &'a BTreeMap<i64, Vec<i64>>,
    known: &'a HashMap<i64, Vec<Vec<f32>>>,
    looked: &'a [Looked],
}

impl Compared<'_> {
    /// A cast as this still is compared with it: without any portrait of `shows` that is the still itself. Only theirs:
    /// a portrait of anyone else that matches this well is a wrong name, and has to count as one.
    fn cast(&self, film: i64, faces: &[Face], shows: &[i64]) -> Vec<Known> {
        self.casts[&film]
            .iter()
            .filter_map(|p| {
                let photos: Vec<Vec<f32>> = self
                    .known
                    .get(p)?
                    .iter()
                    .filter(|n| {
                        !shows.contains(p)
                            || faces
                                .iter()
                                .all(|f| likeness(&f.embedding, n) < SAME_PICTURE)
                    })
                    .cloned()
                    .collect();
                Some(Known { person: *p, photos })
            })
            .collect()
    }

    /// How many portraits were taken for the still itself, and the likeliest of those that were not.
    fn same_pictures(&self) -> (usize, f32) {
        let (mut left_out, mut nearest) = (0, 0.0_f32);
        for l in self.looked {
            for photo in self.frames[l.frame]
                .shows
                .iter()
                .filter_map(|p| self.known.get(p))
                .flatten()
            {
                let most = l
                    .faces
                    .iter()
                    .map(|f| likeness(&f.embedding, photo))
                    .fold(0.0, f32::max);
                if most < SAME_PICTURE {
                    nearest = nearest.max(most);
                } else {
                    left_out += 1;
                }
            }
        }
        (left_out, nearest)
    }

    fn score(&self, rules: &Rules, report: bool) -> Tally {
        let mut t = Tally::default();
        for l in self.looked {
            let f = &self.frames[l.frame];
            let cast = self.cast(f.film, &l.faces, &f.shows);
            let said = identify(&l.faces, &cast, rules);
            let mut line = String::new();
            for person in &f.shows {
                match said.iter().find(|m| m.person == *person) {
                    Some(m) => {
                        t.right += 1;
                        line.push_str(&format!(" nm{person:07} {:.2}", m.likeness));
                    }
                    None => {
                        t.missed += 1;
                        let portrait = cast
                            .iter()
                            .any(|k| k.person == *person && !k.photos.is_empty());
                        t.no_portrait += usize::from(!portrait);
                        t.no_face += usize::from(portrait && l.faces.is_empty());
                        let why = if !portrait { "no portrait" } else { "not sure" };
                        line.push_str(&format!(" nm{person:07} ({why})"));
                    }
                }
            }
            for m in said.iter().filter(|m| !f.shows.contains(&m.person)) {
                t.wrong += 1;
                line.push_str(&format!(" WRONG nm{:07} {:.2}", m.person, m.likeness));
            }
            if report {
                println!(
                    "  {} ({}), {} faces, {} ms:{line}  [{}]",
                    f.title,
                    f.year,
                    l.faces.len(),
                    l.ms,
                    f.file
                );
            }
            // Strangers: the casts of films that share no one with this one.
            let here: HashSet<i64> = self.casts[&f.film]
                .iter()
                .chain(&f.shows)
                .copied()
                .collect();
            for (film, others) in self.casts.iter().filter(|(film, _)| **film != f.film) {
                if others.iter().any(|p| here.contains(p)) {
                    continue;
                }
                let faces = l
                    .faces
                    .iter()
                    .filter(|x| x.found.width >= rules.smallest)
                    .count();
                t.chances += faces;
                t.strangers += identify(&l.faces, &self.cast(*film, &[], &[]), rules).len();
            }
        }
        t
    }
}
