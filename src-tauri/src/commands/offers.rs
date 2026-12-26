//! What the person's own sources have to read (Phase 26). **Thin**: asking and fetching are
//! `sinephile_downloads::chapters`, and what is offered beside what is here is `sinephile_sources::parts`.
//!
//! A chapter that is not on this PC is opened like one that is: `open_book` has it fetched first, and the page says how
//! far that is. The one after it is fetched while it is read, so that going on waits for nothing.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sinephile_downloads::chapters::{self, Coming, Told};
use sinephile_library::books;
use sinephile_library::reading as places;
use sinephile_persistence::repositories::{Numbers, Part, ProfileRepository, Work, WorkRepository};
use sinephile_persistence::Db;
use sinephile_sources::parts::{self, Together};
use sinephile_sources::{overview, Resolver};
use sinephile_works::browse::suits_children;
use sinephile_works::elsewhere;
use tauri::{AppHandle, Emitter, Manager, State};

use super::reading::{beside, changed, part_view, Beside, OpenNext, WorkPart};
use crate::state::AppState;

/// How long what the sources said of a work is taken as said.
const SAID_FOR: Duration = Duration::from_secs(10 * 60);

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// One at a time for each thing: two that want the same chapter fetch it once.
#[derive(Default)]
struct Turns(Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>);

impl Turns {
    async fn take(&self, of: i64) -> tokio::sync::OwnedMutexGuard<()> {
        let turn = {
            let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
            // Those nobody holds or waits for.
            all.retain(|_, turn| Arc::strong_count(turn) > 1);
            Arc::clone(all.entry(of).or_default())
        };
        turn.lock_owned().await
    }
}

fn asking() -> &'static Turns {
    static ASKING: OnceLock<Turns> = OnceLock::new();
    ASKING.get_or_init(Turns::default)
}

fn bringing() -> &'static Turns {
    static BRINGING: OnceLock<Turns> = OnceLock::new();
    BRINGING.get_or_init(Turns::default)
}

/// What was said of a work, by which sources, and when.
type Said = HashMap<i64, (Vec<String>, Instant, Arc<Told>)>;
static SAID: Mutex<Option<Said>> = Mutex::new(None);

/// What the sources have of a work, asked now or a little while ago.
async fn told(state: &AppState, db: &Db, work: &Work) -> Result<(Resolver, Arc<Told>), String> {
    let (resolver, _) = super::playback::resolver(state).await?;
    if super::profiles::kids(state).await && !suits_children(&work.genres) {
        return Ok((resolver, Arc::default()));
    }
    let _turn = asking().take(work.id).await;
    let sources: Vec<String> = resolver.ids().iter().map(|id| (*id).to_owned()).collect();
    let said = || SAID.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((by, when, told)) = said().as_ref().and_then(|s| s.get(&work.id)) {
        if *by == sources && when.elapsed() < SAID_FOR {
            return Ok((resolver, Arc::clone(told)));
        }
    }
    let told = Arc::new(chapters::ask(db, &resolver, work).await.map_err(text)?);
    let mut said = said();
    let all = said.get_or_insert_with(HashMap::new);
    all.retain(|_, (_, when, _)| when.elapsed() < SAID_FOR);
    // A source that did not answer is asked again the next time.
    if told.silent.is_empty() {
        all.insert(work.id, (sources, Instant::now(), Arc::clone(&told)));
    }
    drop(said);
    Ok((resolver, told))
}

fn language_key(profile: i64) -> String {
    format!("works.language.{profile}")
}

async fn language(db: &Db, me: i64, told: &Told) -> Result<Option<String>, String> {
    let wanted = ProfileRepository::new(db).setting(&language_key(me)).await;
    let wanted = wanted.map_err(text)?;
    Ok(parts::language(&told.offered, wanted.as_deref()))
}

/// A work's parts and the ones offered, as one list, each with how far this profile is in it.
async fn listed(
    db: &Db,
    me: i64,
    work: i64,
    told: &Told,
    language: Option<&str>,
) -> Result<Vec<Together>, String> {
    let here = WorkRepository::new(db)
        .parts(me, work)
        .await
        .map_err(text)?;
    let mut all = parts::together(here, &told.offered, language);
    let far = elsewhere::reached(db, me, work).await.map_err(text)?;
    parts::read_as_far(&mut all, far.chapter, far.volume);
    Ok(all)
}

/// The parts by themselves, and which of them can be opened.
fn apart(all: &[Together]) -> (Vec<Part>, HashSet<i64>) {
    let there = all
        .iter()
        .filter(|t| t.part.file.is_some() || t.offered.is_some());
    (
        all.iter().map(|t| t.part.clone()).collect(),
        there.map(|t| t.part.id).collect(),
    )
}

/// A work's parts, those the person's sources have among them.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct FromSources {
    /// Some source of theirs has things to read. Where none has, everything else is empty.
    pub asked: bool,
    /// Those that did not answer, by name.
    pub silent: Vec<String>,
    /// How many parts a source has that are not on this PC.
    pub offered: u32,
    pub parts: Vec<WorkPart>,
    pub next: Option<OpenNext>,
    pub languages: Vec<String>,
    pub language: Option<String>,
}

/// What the sources have of a work. `language` is the one to read in from now on, when somebody chose.
#[tauri::command]
#[specta::specta]
pub async fn from_sources(
    state: State<'_, AppState>,
    id: i32,
    language: Option<String>,
) -> Result<FromSources, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    if let Some(language) = &language {
        ProfileRepository::new(&db)
            .set_setting(&language_key(me), language)
            .await
            .map_err(text)?;
    }
    let works = WorkRepository::new(&db);
    let Some(work) = works.work(i64::from(id)).await.map_err(text)? else {
        return Ok(FromSources::default());
    };
    let (_, told) = told(&state, &db, &work).await?;
    if told.asked == 0 {
        return Ok(FromSources::default());
    }
    let (_, ctx) = super::playback::resolver(&state).await?;
    let named = |id: &str| overview::display_name(id, &ctx.addons);
    let language = self::language(&db, me, &told).await?;
    let all = listed(&db, me, work.id, &told, language.as_deref()).await?;
    let (only, there) = apart(&all);
    let next = places::to_open_among(work.id, &only, |p| there.contains(&p.id));
    Ok(FromSources {
        asked: true,
        silent: told.silent.iter().map(|id| named(id)).collect(),
        offered: all
            .iter()
            .filter(|t| t.part.file.is_none() && t.offered.is_some())
            .count() as u32,
        next: next.map(|n| OpenNext {
            part: n.part.id as i32,
            begun: n.begun,
            name: n.part.name,
        }),
        languages: parts::languages(&told.offered),
        language,
        parts: all
            .into_iter()
            .map(|t| {
                let from = t.offered.map(|o| named(&o.candidate.provenance.backend));
                WorkPart {
                    from,
                    ..part_view(t.part)
                }
            })
            .collect(),
    })
}

/// What a part is called and numbered: enough to find it by among what is offered.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PartKey {
    pub name: String,
    pub volume: Option<f64>,
    pub chapter: Option<f64>,
    /// It is listed as read, by what a list elsewhere said.
    pub read: bool,
}

/// The part a source offers under this number, made one of the work's so that it can be opened and its place kept.
#[tauri::command]
#[specta::specta]
pub async fn take_part(
    state: State<'_, AppState>,
    work: i32,
    part: PartKey,
) -> Result<i32, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let numbers = Numbers {
        volume: part.volume,
        chapter: part.chapter,
    };
    let me = state.profile().await?;
    let id = elsewhere::take(&db, me, i64::from(work), numbers, &part.name, part.read)
        .await
        .map_err(text)?;
    Ok(id as i32)
}

/// Every part the sources have of a work, made one of its own, so that all of it can be marked read.
pub(super) async fn take_all(state: &AppState, db: &Db, me: i64, id: i64) -> Result<(), String> {
    let works = WorkRepository::new(db);
    let Some(work) = works.work(id).await.map_err(text)? else {
        return Ok(());
    };
    let (_, told) = told(state, db, &work).await?;
    let language = language(db, me, &told).await?;
    let here = works.parts(me, id).await.map_err(text)?;
    for Together { part, .. } in parts::together(here, &told.offered, language.as_deref()) {
        if part.id < 0 {
            works
                .part(id, part.numbers, &part.name)
                .await
                .map_err(text)?;
        }
    }
    Ok(())
}

/// How far a chapter that is being fetched has come (`book-coming`).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct BookComing {
    pub part: i32,
    pub name: String,
    /// Which source has it.
    pub from: String,
    /// Pages, or bytes where it is one file: none is larger than two gigabytes.
    pub done: u32,
    pub of: Option<u32>,
    pub pages: bool,
}

/// A part with no file here, fetched from the source that has it. Returns where it is now.
pub(super) async fn bring(app: &AppHandle, work: &Work, part: &Part) -> Result<PathBuf, String> {
    const GONE: &str = "The file is not here any more.";
    let state = app.state::<AppState>();
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let _turn = bringing().take(part.id).await;
    // Fetched while this waited its turn.
    let parts = WorkRepository::new(&db).parts(me, work.id).await;
    let now = parts.map_err(text)?.into_iter().find(|p| p.id == part.id);
    let file = now.and_then(|p| p.file).map(|f| PathBuf::from(f.path));
    if let Some(path) = file.filter(|p| p.exists()) {
        return Ok(path);
    }
    let (resolver, told) = told(&state, &db, work).await?;
    if told.asked == 0 {
        return Err(GONE.into());
    }
    let language = language(&db, me, &told).await?;
    let offer = parts::of(&told.offered, part, language.as_deref());
    let offer = offer.ok_or("None of your sources has this any more, and it is not on this PC.")?;
    let (_, ctx) = super::playback::resolver(&state).await?;
    let from = overview::display_name(&offer.candidate.provenance.backend, &ctx.addons);
    let coming = |c: Coming| {
        let _ = app.emit(
            "book-coming",
            BookComing {
                part: part.id as i32,
                name: part.name.clone(),
                from: from.clone(),
                done: u32::try_from(c.done).unwrap_or(u32::MAX),
                of: c.of.and_then(|n| u32::try_from(n).ok()),
                pages: c.pages,
            },
        );
    };
    let (fetched, looked_at) = kept();
    let started = Instant::now();
    let path = chapters::bring(
        &db,
        &resolver,
        client(),
        (offer, part.id),
        (&fetched, &looked_at),
        &coming,
    )
    .await
    .map_err(text)?;
    tracing::info!(
        ms = started.elapsed().as_millis() as u32,
        "a chapter fetched"
    );
    changed(app);
    Ok(path)
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(chapters::client)
}

/// What is before and after a part, those the person's sources have among them.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct Around {
    /// Some source of theirs was asked.
    pub asked: bool,
    pub before: Option<Beside>,
    pub after: Option<Beside>,
}

/// What is before and after an open book. The one after it is fetched now, if it is not here.
#[tauri::command]
#[specta::specta]
pub async fn book_around(
    app: AppHandle,
    state: State<'_, AppState>,
    part: i32,
) -> Result<Around, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let works = WorkRepository::new(&db);
    let id = i64::from(part);
    let Some(work) = works.work_of(id).await.map_err(text)? else {
        return Ok(Around::default());
    };
    let Some(work) = works.work(work).await.map_err(text)? else {
        return Ok(Around::default());
    };
    let (_, told) = told(&state, &db, &work).await?;
    let language = language(&db, me, &told).await?;
    let all = listed(&db, me, work.id, &told, language.as_deref()).await?;
    let (only, there) = apart(&all);
    let (before, after) = places::around_among(&only, id, |p| there.contains(&p.id));
    let known = |part: Option<&Part>| {
        let part = part.cloned();
        let (db, work) = (&db, work.id);
        async move {
            let Some(mut part) = part else {
                return Ok::<_, String>(None);
            };
            if part.id < 0 {
                part.id = elsewhere::take(db, me, work, part.numbers, &part.name, part.finished)
                    .await
                    .map_err(text)?;
            }
            Ok(Some(part))
        }
    };
    let (before, after) = (known(before).await?, known(after).await?);
    if let Some(next) = after.clone().filter(|p| p.file.is_none()) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // Asked for again, and what is wrong said, when somebody goes on to it.
            if let Err(error) = bring(&app, &work, &next).await {
                tracing::info!(%error, "the next chapter did not come");
            }
        });
    }
    Ok(Around {
        asked: told.asked > 0,
        before: before.as_ref().map(beside),
        after: after.as_ref().map(beside),
    })
}

/// Where chapters fetched to be read are kept, and where one that has to be unpacked is while it is looked at.
fn kept() -> (PathBuf, PathBuf) {
    let here = crate::logging::data_dir().join("cache").join("reading");
    (here.join("fetched"), here.join("looked-at"))
}

/// At launch: what was fetched to be read, kept within its bounds, and forgotten where somebody deleted it.
pub(crate) async fn tidy(app: &AppHandle) {
    let Some(db) = app.state::<AppState>().db() else {
        return;
    };
    match books::trim(&db, chapters::CAP, None).await {
        Ok(0) => {}
        Ok(gone) => {
            tracing::info!(gone, "fetched chapters let go of");
            changed(app);
        }
        Err(error) => tracing::warn!(%error, "fetched chapters could not be looked through"),
    }
    let (fetched, looked_at) = kept();
    sinephile_reading::archive::sweep(&looked_at);
    match chapters::sweep(&db, &fetched, Duration::from_secs(3600)).await {
        Ok(0) => {}
        Ok(gone) => tracing::info!(gone, "half-fetched chapters deleted"),
        Err(error) => tracing::warn!(%error, "half-fetched chapters could not be looked for"),
    }
}
