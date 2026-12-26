//! Reading (Phase 26): the shelf, a work's page, and the books that are open. **Thin**: opening files is
//! `sinephile_reading`, whose place is whose is `sinephile_library::reading`, finding is `sinephile_works`, and what
//! to read next is `sinephile_taste::reading`.
//!
//! Pages and covers are pictures, and are not sent through the bridge the rest of the app talks over: the page asks for
//! them by address, `http://page.localhost/…`, which this app answers itself ([`serve`]) and nobody else can.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sinephile_library::books;
use sinephile_library::covers::Covers;
use sinephile_library::reading::{self as places, Standing};
use sinephile_metadata_api::anilist::AniList;
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{
    CredentialRepository, Numbers, Pair, Part, PartFile, Place, ProfileRepository, Work,
    WorkRepository,
};
use sinephile_persistence::Db;
use sinephile_reading::desk::{self, Desk};
use sinephile_reading::info::Direction;
use sinephile_reading::{cover, Book, Picture};
use sinephile_taste::reading as suggest;
use sinephile_works::browse::{browse, suits_children, Ask, Order};
use sinephile_works::WorkIndex;
use tauri::http::{Request, Response};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::home::{home_cards, HomeCard};
use crate::commands::profiles::is_private;
use crate::state::AppState;
use crate::tiers::Tier;

/// How long the list of works is held with nobody looking at it.
const HELD_FOR: Duration = Duration::from_secs(10 * 60);
/// Cards on the shelf before "All".
const ON_SHELF: usize = 40;
/// Cards a page of the list.
const A_PAGE: usize = 60;
/// Characters shown of what a work is about: its beginning, because the article goes on to tell how it ends.
const TOLD: usize = 420;
/// A page narrower than this share of its height is a strip to be scrolled.
const STRIP: f64 = 2.2;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// ---- what is held --------------------------------------------------------------

struct Room {
    desk: Desk,
    covers: Covers,
    /// In every address of a page, so that a page of the last time the app ran is not taken for one of this.
    stamp: u64,
}

fn room() -> &'static Room {
    static ROOM: OnceLock<Room> = OnceLock::new();
    ROOM.get_or_init(|| {
        let dir = crate::logging::data_dir().join("cache").join("reading");
        Room {
            desk: Desk::new(dir.join("open")),
            covers: Covers::new(dir.join("covers")),
            stamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        }
    })
}

/// Every work, what the screen made of them, and which are here.
struct Shelves {
    index: WorkIndex,
    pairs: Vec<Pair>,
    /// Each work with files here: the one whose cover it wears, and how many there are.
    here: HashMap<i64, (PartFile, usize)>,
}

type Held = Option<(Arc<Shelves>, Instant)>;
static SHELVES: Mutex<Held> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Held> {
    SHELVES.lock().unwrap_or_else(|e| e.into_inner())
}

async fn shelves(db: &Db) -> Result<Arc<Shelves>, String> {
    if let Some((shelves, used)) = held().as_mut() {
        *used = Instant::now();
        return Ok(Arc::clone(shelves));
    }
    let works = WorkRepository::new(db);
    let mut here: HashMap<i64, (PartFile, usize)> = HashMap::new();
    for (work, _, file) in works.files().await.map_err(text)? {
        here.entry(work).or_insert((file, 0)).1 += 1;
    }
    let shelves = Arc::new(Shelves {
        index: books::index(db).await.map_err(text)?,
        pairs: works.on_screen().await.map_err(text)?,
        here,
    });
    *held() = Some((Arc::clone(&shelves), Instant::now()));
    Ok(shelves)
}

/// Something about the works or their files changed: read again when next asked, and the page told.
pub(crate) fn changed(app: &AppHandle) {
    *held() = None;
    let _ = app.emit("reading-changed", ());
}

/// Let go of what nobody is using: books left open, the list of works, and chapters fetched long ago.
pub async fn upkeep(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(60)).await;
    super::offers::tidy(&app).await;
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let closed = room().desk.idle(desk::IDLE);
        if closed > 0 {
            tracing::info!(closed, "books closed after a while");
        }
        let mut held = held();
        if held
            .as_ref()
            .is_some_and(|(_, used)| used.elapsed() >= HELD_FOR)
        {
            *held = None;
        }
    }
}

// ---- cards ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum WorkForm {
    Manga,
    Webtoon,
    LightNovel,
    Comic,
    Book,
}

impl From<Form> for WorkForm {
    fn from(form: Form) -> Self {
        match form {
            Form::Manga => Self::Manga,
            Form::Webtoon => Self::Webtoon,
            Form::LightNovel => Self::LightNovel,
            Form::Comic => Self::Comic,
            Form::Book => Self::Book,
        }
    }
}

impl From<WorkForm> for Form {
    fn from(form: WorkForm) -> Self {
        match form {
            WorkForm::Manga => Self::Manga,
            WorkForm::Webtoon => Self::Webtoon,
            WorkForm::LightNovel => Self::LightNovel,
            WorkForm::Comic => Self::Comic,
            WorkForm::Book => Self::Book,
        }
    }
}

/// A work as a shelf shows it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WorkCard {
    pub id: i32,
    pub title: String,
    pub year: Option<i32>,
    pub form: WorkForm,
    pub made_by: Option<String>,
    pub genres: Vec<String>,
    /// Where its cover is, for a work with files here.
    pub cover: Option<String>,
    /// How many files of it are here.
    pub here: i32,
    pub note: Option<String>,
    /// How far into the part it opens at, 0 to 1.
    pub progress: Option<f64>,
}

/// The first page of a chapter fetched to be read is a page like any other, and no cover.
fn cover_at(file: &PartFile) -> Option<String> {
    (!file.fetched).then(|| format!("http://page.localhost/cover/{}-{}", file.id, file.size))
}

fn made_by(names: &[String]) -> Option<String> {
    match names {
        [] => None,
        [one] => Some(one.clone()),
        [one, two] => Some(format!("{one} and {two}")),
        [one, ..] => Some(format!("{one} and others")),
    }
}

impl Shelves {
    fn card(&self, id: i64) -> Option<WorkCard> {
        let work = self.index.get(id)?;
        let here = self.here.get(&id);
        Some(WorkCard {
            id: id as i32,
            title: work.title.clone(),
            year: work.year.map(|y| y as i32),
            form: work.form.into(),
            made_by: made_by(&work.makers),
            genres: work.genres.iter().take(3).cloned().collect(),
            cover: here.and_then(|(file, _)| cover_at(file)),
            here: here.map_or(0, |(_, files)| *files as i32),
            note: None,
            progress: None,
        })
    }

    fn cards(&self, ids: &[i64], children: bool) -> Vec<WorkCard> {
        ids.iter()
            .filter(|id| !children || self.suits(**id))
            .filter_map(|id| self.card(*id))
            .collect()
    }

    fn suits(&self, id: i64) -> bool {
        self.index
            .get(id)
            .is_some_and(|w| suits_children(&w.genres))
    }
}

// ---- the Reading screen ----------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WorkRail {
    pub key: String,
    pub title: String,
    pub works: Vec<WorkCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ReadingHome {
    /// Being read, the last read first.
    pub going: Vec<WorkCard>,
    /// Saved to read.
    pub saved: Vec<WorkCard>,
    /// With files here, the newest first, and how many there are in all.
    pub shelf: Vec<WorkCard>,
    pub shelf_total: i32,
    pub rails: Vec<WorkRail>,
    /// How many works the app knows of, and whether it is asking about more.
    pub known: i32,
    pub asking: bool,
}

/// What this profile is reading, a card each. Home shows it too, so it does not ask for the list of every work.
async fn going(state: &AppState, me: i64, children: bool) -> Result<Vec<WorkCard>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let going = places::being_read(&db, me, 20).await.map_err(text)?;
    let ids: Vec<i64> = going.iter().map(|g| g.work).collect();
    let works = WorkRepository::new(&db).works(&ids).await.map_err(text)?;
    let of: HashMap<i64, &Work> = works.iter().map(|w| (w.id, w)).collect();
    Ok(going
        .into_iter()
        .filter_map(|going| {
            let work = *of.get(&going.work)?;
            if children && !suits_children(&work.genres) {
                return None;
            }
            let mut makers: Vec<String> = work.makers.iter().map(|m| m.name.clone()).collect();
            makers.dedup();
            Some(WorkCard {
                id: work.id as i32,
                title: work.title.clone(),
                year: work.year.map(|y| y as i32),
                form: work.form.into(),
                made_by: made_by(&makers),
                genres: work.genres.iter().take(3).cloned().collect(),
                // The cover of what is being read, not of the first.
                cover: going.part.file.as_ref().and_then(cover_at),
                here: 1,
                progress: progress(&going.part),
                // A book of one part is called what it is called: its maker is said instead.
                note: (going.part.numbers != Numbers::default()).then_some(going.part.name),
            })
        })
        .collect())
}

fn progress(part: &Part) -> Option<f64> {
    let place = part.place.as_ref()?;
    (places::standing(part) == Standing::Begun && place.of > 0)
        .then(|| (place.at as f64 / place.of as f64).clamp(0.0, 1.0))
}

/// What Home says of reading.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct ReadingOnHome {
    pub going: Vec<WorkCard>,
    /// What the screen made of the works somebody read and liked.
    pub to_watch: Vec<HomeCard>,
}

/// Nothing, and at once, for somebody who reads nothing.
#[tauri::command]
#[specta::specta]
pub async fn reading_on_home(state: State<'_, AppState>) -> Result<ReadingOnHome, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let (repo, profiles) = (WorkRepository::new(&db), ProfileRepository::new(&db));
    let rated = profiles.ratings_stored(me).await.map_err(text)?;
    let rated: Vec<i64> = rated.iter().map(|r| r.0).collect();
    if repo.last_read(me, 1).await.map_err(text)?.is_empty()
        && profiles.readings(me).await.map_err(text)?.is_empty()
        && repo.works(&rated).await.map_err(text)?.is_empty()
    {
        return Ok(ReadingOnHome::default());
    }
    let children = crate::commands::profiles::kids(&state).await;
    let today = sinephile_taste::model::day_of(&sinephile_downloads::now_iso()).unwrap_or(0.0);
    let signals = sinephile_taste::model::signals(&db, me, today)
        .await
        .map_err(text)?;
    let mine = suggest::Mine {
        modes: &[],
        met: &signals.iter().map(|s| s.0).collect(),
        weighed: &sinephile_taste::modes::weigh(&signals),
        company: &suggest::Company::new(),
        children,
    };
    let made = suggest::made_into(&repo.on_screen().await.map_err(text)?, mine, 20);
    let from: HashMap<i64, i64> = made.iter().copied().collect();
    let works: Vec<i64> = made.iter().map(|(_, work)| *work).collect();
    let names: HashMap<i64, String> = repo
        .works(&works)
        .await
        .map_err(text)?
        .into_iter()
        .map(|w| (w.id, w.title))
        .collect();
    let titles: Vec<i64> = made.iter().map(|(title, _)| *title).collect();
    let mut to_watch = watchable(&db, &titles, children).await?;
    for card in &mut to_watch {
        let work = from.get(&i64::from(card.id)).and_then(|w| names.get(w));
        card.note = work.map(|name| format!("Made from {name}, which you read"));
    }
    Ok(ReadingOnHome {
        going: going(&state, me, children).await?,
        to_watch,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn reading_home(state: State<'_, AppState>) -> Result<ReadingHome, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let children = crate::commands::profiles::kids(&state).await;
    let shelves = shelves(&db).await?;
    let going = going(&state, me, children).await?;
    let saved = ProfileRepository::new(&db)
        .to_read(me)
        .await
        .map_err(text)?;
    let on_shelf: Vec<i64> = WorkRepository::new(&db)
        .shelf()
        .await
        .map_err(text)?
        .iter()
        .map(|s| s.work)
        .collect();
    let mut shelf = shelves.cards(&on_shelf, children);
    let shelf_total = shelf.len() as i32;
    shelf.truncate(ON_SHELF);
    Ok(ReadingHome {
        saved: shelves.cards(&saved, children),
        rails: rails(&state, &shelves, me, children).await?,
        going,
        shelf,
        shelf_total,
        known: shelves.index.len() as i32,
        asking: ASKING.load(Ordering::Relaxed),
    })
}

async fn rails(
    state: &AppState,
    shelves: &Shelves,
    me: i64,
    children: bool,
) -> Result<Vec<WorkRail>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let today = sinephile_taste::model::day_of(&sinephile_downloads::now_iso()).unwrap_or(0.0);
    let signals = sinephile_taste::model::signals(&db, me, today)
        .await
        .map_err(text)?;
    let mut met: HashSet<i64> = signals.iter().map(|s| s.0).collect();
    met.extend(shelves.here.keys());
    let weighed = sinephile_taste::modes::weigh(&signals);
    let engine = state.engine();
    let mut engine = match &engine {
        Some(engine) => Some(engine.lock().await),
        None => None,
    };
    let semantic = engine.as_mut().and_then(|e| e.semantic_mut());
    let modes = match &semantic {
        Some(s) => {
            let kept = &crate::commands::home::MODELS;
            kept.get(&db, s, me, today).await.map_err(text)?.0
        }
        None => Vec::new(),
    };
    let members: Vec<i64> = modes.iter().flat_map(|m| m.members.clone()).collect();
    let company = suggest::company(&db, &members).await.map_err(text)?;
    let mine = suggest::Mine {
        modes: &modes,
        met: &met,
        weighed: &weighed,
        company: &company,
        children,
    };
    let names: HashMap<i64, String> =
        sinephile_persistence::repositories::MediaRepository::new(&db)
            .facts(&suggest::named(mine))
            .await
            .map_err(text)?
            .into_iter()
            .map(|f| (f.id, f.title))
            .collect();
    let library = suggest::Library {
        index: &shelves.index,
        pairs: &shelves.pairs,
        reading: semantic.as_ref().map(|s| &s.reading),
    };
    Ok(suggest::rails(library, mine, &names)
        .into_iter()
        .map(|rail| WorkRail {
            key: rail.key.into(),
            title: rail.title,
            works: rail
                .works
                .into_iter()
                .filter_map(|(id, note)| {
                    Some(WorkCard {
                        note,
                        ..shelves.card(id)?
                    })
                })
                .collect(),
        })
        .collect())
}

/// What is asked of the list of works.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct WorkAsk {
    pub forms: Vec<WorkForm>,
    pub genre: Option<String>,
    pub audience: Option<String>,
    pub decade: Option<i32>,
    /// Only those with files here.
    pub here: bool,
    /// "known", "newest" or "title".
    pub order: String,
    /// The page this letter begins on ("A" to "Z", or "#"), in order of title.
    pub letter: Option<String>,
    /// From 0.
    pub page: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WorkChoice {
    pub name: String,
    pub works: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WorkList {
    pub works: Vec<WorkCard>,
    pub total: i32,
    pub page: i32,
    pub pages: i32,
    /// The letters some work found begins with.
    pub letters: Vec<String>,
    /// Asked for by a letter: where on the page its first work is.
    pub focus: Option<i32>,
    pub genres: Vec<WorkChoice>,
    pub audiences: Vec<WorkChoice>,
    pub decades: Vec<WorkChoice>,
}

#[tauri::command]
#[specta::specta]
pub async fn browse_works(state: State<'_, AppState>, ask: WorkAsk) -> Result<WorkList, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let shelves = shelves(&db).await?;
    let ask_for = Ask {
        forms: ask.forms.into_iter().map(Form::from).collect(),
        genre: ask.genre,
        audience: ask.audience,
        decade: ask.decade.map(i64::from),
        children: crate::commands::profiles::kids(&state).await,
        among: ask.here.then(|| shelves.here.keys().copied().collect()),
        order: match ask.order.as_str() {
            "newest" => Order::Newest,
            "title" => Order::Title,
            _ => Order::Known,
        },
        letter: ask.letter.and_then(|l| l.chars().next()),
    };
    let page = browse(
        &shelves.index,
        &ask_for,
        usize::try_from(ask.page).unwrap_or(0),
        A_PAGE,
    );
    let choice = |(name, works): (String, usize)| WorkChoice {
        name,
        works: works as i32,
    };
    Ok(WorkList {
        works: shelves.cards(&page.ids, false),
        total: page.total as i32,
        page: page.page as i32,
        pages: page.pages as i32,
        letters: page.letters.iter().map(char::to_string).collect(),
        focus: page.focus.map(|at| at as i32),
        genres: page.genres.into_iter().map(choice).collect(),
        audiences: page.audiences.into_iter().map(choice).collect(),
        decades: page
            .decades
            .into_iter()
            .map(|(year, works)| choice((year.to_string(), works)))
            .collect(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WorksFound {
    pub works: Vec<WorkCard>,
    /// Something to read is what was asked for, "manga about" or "books by", or the first is called just what was typed.
    pub meant: bool,
}

/// Works for a search, by name, by maker and by what they are about.
#[tauri::command]
#[specta::specta]
pub async fn search_works(state: State<'_, AppState>, query: String) -> Result<WorksFound, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let shelves = shelves(&db).await?;
    let children = crate::commands::profiles::kids(&state).await;
    let asked = sinephile_works::index::asked(&query);
    let about = asked.rest;
    let mut near = Vec::new();
    if let Some(engine) = state.engine() {
        let mut engine = engine.lock().await;
        if let Some(s) = engine.semantic_mut().filter(|s| !s.reading.is_empty()) {
            if !about.is_empty() {
                let vector = s.embedder.embed_query(&about).map_err(text)?;
                let vector = sinephile_embedding::quantise::quantise(&vector).values;
                near = s.reading.nearest(&vector, 40, |id| {
                    shelves.index.get(id).is_some() && (!children || shelves.suits(id))
                });
            }
        }
    }
    let mut found = shelves.index.find(&query, &near, 40);
    found.retain(|f| !children || shelves.suits(f.id));
    let meant = !asked.forms.is_empty()
        || found
            .first()
            .is_some_and(|f| shelves.index.is_called(f.id, &query));
    let works = found
        .into_iter()
        .filter_map(|f| shelves.card(f.id))
        .collect();
    Ok(WorksFound { works, meant })
}

// ---- a work's page ---------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PartStanding {
    Unread,
    Begun,
    Finished,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WorkPart {
    pub id: i32,
    pub name: String,
    pub cover: Option<String>,
    /// Its file is here, and can be opened.
    pub here: bool,
    /// That file was fetched to be read, and goes again when room is wanted.
    pub fetched: bool,
    /// Where, for "Show in folder".
    pub path: Option<String>,
    pub standing: PartStanding,
    pub progress: Option<f64>,
    pub volume: Option<f64>,
    pub chapter: Option<f64>,
    /// The person's own source that has it, whether or not it is here too.
    pub from: Option<String>,
}

pub(super) fn part_view(part: Part) -> WorkPart {
    WorkPart {
        volume: part.numbers.volume,
        chapter: part.numbers.chapter,
        from: None,
        standing: match places::standing(&part) {
            Standing::Unread => PartStanding::Unread,
            Standing::Begun => PartStanding::Begun,
            Standing::Finished => PartStanding::Finished,
        },
        progress: progress(&part),
        id: part.id as i32,
        cover: part.file.as_ref().and_then(cover_at),
        here: part.file.is_some(),
        fetched: part.file.as_ref().is_some_and(|f| f.fetched),
        path: part.file.filter(|f| !f.fetched).map(|f| f.path),
        name: part.name,
    }
}

/// The part to open next, and whether the work was begun.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct OpenNext {
    pub part: i32,
    pub name: String,
    pub begun: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct MakerView {
    pub name: String,
    /// "Story", "Art", or nothing when one did both or it is not known.
    pub did: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WorkView {
    pub card: WorkCard,
    pub makers: Vec<MakerView>,
    pub genres: Vec<String>,
    /// "seinen", "shōjo": whom a manga is for.
    pub audience: Option<String>,
    pub ended: Option<i32>,
    pub volumes: Option<i32>,
    pub chapters: Option<i32>,
    /// How it begins, and where that was told.
    pub about: Option<String>,
    pub article: Option<String>,
    pub parts: Vec<WorkPart>,
    pub next: Option<OpenNext>,
    pub saved: bool,
    pub on_screen: Vec<HomeCard>,
}

/// "Story" and "Art" are said only where one person did one and another the other.
fn makers(work: &Work) -> Vec<MakerView> {
    let drew: HashSet<&str> = work
        .makers
        .iter()
        .filter(|m| m.drew)
        .map(|m| m.name.as_str())
        .collect();
    let wrote: HashSet<&str> = work
        .makers
        .iter()
        .filter(|m| !m.drew)
        .map(|m| m.name.as_str())
        .collect();
    let apart = !drew.is_empty() && !wrote.is_empty() && drew != wrote;
    let mut said = HashSet::new();
    work.makers
        .iter()
        .filter(|m| said.insert(m.name.as_str()))
        .map(|m| MakerView {
            did: match (
                wrote.contains(m.name.as_str()),
                drew.contains(m.name.as_str()),
            ) {
                (true, false) if apart => Some("Story".into()),
                (false, true) if apart => Some("Art".into()),
                _ => None,
            },
            name: m.name.clone(),
        })
        .collect()
}

/// A work's page; `None` for a title that is not one.
#[tauri::command]
#[specta::specta]
pub async fn work(state: State<'_, AppState>, id: i32) -> Result<Option<WorkView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let id = i64::from(id);
    let repo = WorkRepository::new(&db);
    let Some(work) = repo.work(id).await.map_err(text)? else {
        return Ok(None);
    };
    let children = crate::commands::profiles::kids(&state).await;
    let shelves = shelves(&db).await?;
    let made: Vec<i64> = shelves
        .pairs
        .iter()
        .filter(|p| p.work == id)
        .map(|p| p.title)
        .collect();
    let next = places::to_open(&db, me, id).await.map_err(text)?;
    Ok(Some(WorkView {
        card: shelves
            .card(id)
            .ok_or("this work is not in the catalogue any more")?,
        makers: makers(&work),
        audience: work.audience.clone(),
        ended: work.ended.map(|y| y as i32),
        volumes: work.volumes.map(|n| n as i32),
        chapters: work.chapters.map(|n| n as i32),
        about: work
            .synopsis
            .as_deref()
            .map(|s| sinephile_embedding::story::beginning(s, TOLD)),
        article: work.article.as_deref().map(|title| {
            let mut address = url::Url::parse("https://en.wikipedia.org/wiki/").expect("fixed");
            address.set_path(&format!("wiki/{}", title.replace(' ', "_")));
            address.to_string()
        }),
        parts: repo
            .parts(me, id)
            .await
            .map_err(text)?
            .into_iter()
            .map(part_view)
            .collect(),
        next: next.map(|n| OpenNext {
            part: n.part.id as i32,
            name: n.part.name,
            begun: n.begun,
        }),
        saved: ProfileRepository::new(&db)
            .on_watchlist(me, id)
            .await
            .map_err(text)?,
        on_screen: watchable(&db, &made, children).await?,
        genres: work.genres,
    }))
}

async fn watchable(db: &Db, ids: &[i64], children: bool) -> Result<Vec<HomeCard>, String> {
    let mut cards = home_cards(db, ids).await?;
    if children {
        let ids: Vec<i64> = cards.iter().map(|c| i64::from(c.id)).collect();
        let suits = sinephile_persistence::repositories::MediaRepository::new(db)
            .suitable_for_children(&ids)
            .await
            .map_err(text)?;
        cards.retain(|c| suits.contains(&i64::from(c.id)));
    }
    Ok(cards)
}

/// What is like one title, to watch and to read.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct LikeIt {
    /// For a work's page: a film's has its own.
    pub to_watch: Vec<HomeCard>,
    pub to_read: Vec<WorkCard>,
}

/// A page waits this long for what AniList's people recommend, once a week for one title.
const ANILIST_WAITS: Duration = Duration::from_millis(1500);

/// What is like one title, watched or read (`suggest::near`). Asked for apart from the page itself, which does not wait.
#[tauri::command]
#[specta::specta]
pub async fn like_it(state: State<'_, AppState>, id: i32) -> Result<LikeIt, String> {
    let (Some(db), Some(engine)) = (state.db(), state.engine()) else {
        return Ok(LikeIt::default());
    };
    let id = i64::from(id);
    let shelves = shelves(&db).await?;
    let told_as = suggest::told_as(&shelves.pairs, id);
    let ask = async {
        let anilist = AniList::new(state.http.as_ref()).await;
        sinephile_catalogue::live::ask_about(&db, &anilist, &told_as).await
    };
    if let Ok(Err(error)) = tokio::time::timeout(ANILIST_WAITS, ask).await {
        tracing::warn!(%error, "what AniList's people recommend was not kept");
    }
    let children = crate::commands::profiles::kids(&state).await;
    let mut engine = engine.lock().await;
    let Some(semantic) = engine.semantic_mut() else {
        return Ok(LikeIt::default());
    };
    let library = suggest::Library {
        index: &shelves.index,
        pairs: &shelves.pairs,
        reading: Some(&semantic.reading),
    };
    let fits =
        |w: &sinephile_persistence::repositories::WorkNames| !children || suits_children(&w.genres);
    let near = suggest::near(&db, semantic, library, id, fits, 20)
        .await
        .map_err(text)?;
    drop(engine);
    let to_watch = match shelves.index.get(id) {
        Some(work) => {
            let mut films = watchable(&db, &near.seen, children).await?;
            films.retain(|f| !suggest::of_its_world(&work.title, &f.title));
            films
        }
        None => Vec::new(),
    };
    Ok(LikeIt {
        to_watch,
        to_read: shelves.cards(&near.works, children),
    })
}

/// What a film or a show was made from.
#[tauri::command]
#[specta::specta]
pub async fn made_from(state: State<'_, AppState>, id: i32) -> Result<Vec<WorkCard>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let shelves = shelves(&db).await?;
    let children = crate::commands::profiles::kids(&state).await;
    let id = i64::from(id);
    let from: Vec<i64> = shelves
        .pairs
        .iter()
        .filter(|p| p.title == id)
        .map(|p| p.work)
        .collect();
    Ok(shelves.cards(&from, children))
}

/// Mark a part, or every part of a work, read or not.
#[tauri::command]
#[specta::specta]
pub async fn mark_read(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
    whole: bool,
    read: bool,
) -> Result<(), String> {
    use sinephile_persistence::repositories::WatchScope;
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let scope = if whole {
        if read {
            super::offers::take_all(&state, &db, me, i64::from(id)).await?;
        }
        WatchScope::Series(i64::from(id))
    } else {
        WatchScope::Title(i64::from(id))
    };
    ProfileRepository::new(&db)
        .set_watched(me, scope, read)
        .await
        .map_err(text)?;
    if read {
        crate::commands::anilist::soon(&app, me);
    }
    Ok(())
}

/// "Wrong match?": these files are of another work, or of one of their own (`to` of nothing), and stay there.
/// Returns the work they are of now.
#[tauri::command]
#[specta::specta]
pub async fn choose_work(
    app: AppHandle,
    state: State<'_, AppState>,
    from: i32,
    to: Option<i32>,
) -> Result<i32, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let to = books::choose(&db, i64::from(from), to.map(i64::from))
        .await
        .map_err(text)?;
    changed(&app);
    Ok(to as i32)
}

// ---- an open book ----------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
pub struct PageSize {
    /// 0 for a page that is not unpacked yet, or is damaged.
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct BookMark {
    pub title: String,
    /// The page it begins on, from 0; in a book of words, the character.
    pub at: u32,
    /// In a book of words, which part that is in.
    pub part: u32,
    pub deep: u8,
}

/// The part before or after.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Beside {
    pub part: i32,
    pub name: String,
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct WordPart {
    pub start: u32,
    pub chars: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct BookView {
    /// What it is asked for by while it is open.
    pub book: u32,
    /// Where its pages are: this and a page's number.
    pub address: String,
    pub part: i32,
    pub work: i32,
    pub title: String,
    pub name: String,
    pub form: WorkForm,
    /// Pages of a book of pictures; 0 for one of words.
    pub pages: u32,
    /// Drawn anew at whatever size is asked for (a PDF).
    pub drawn: bool,
    /// What the book suggests, until somebody chooses.
    pub right_to_left: bool,
    pub strip: bool,
    pub marks: Vec<BookMark>,
    /// The parts of a book of words, and its characters in all.
    pub words: Vec<WordPart>,
    pub chars: u32,
    pub language: Option<String>,
    /// Where it was left: a page from 1, or a character. 0 for the beginning.
    pub at: u32,
    pub before: Option<Beside>,
    pub after: Option<Beside>,
}

pub(super) fn beside(part: &Part) -> Beside {
    Beside {
        part: part.id as i32,
        name: part.name.clone(),
        cover: part.file.as_ref().and_then(cover_at),
    }
}

/// The sizes of a book's pages, as far as they are known now.
fn sizes(book: &Book, of: impl Iterator<Item = usize>) -> Vec<PageSize> {
    let Book::Pictures(book) = book else {
        return Vec::new();
    };
    of.map(|page| match book.shape(page).flatten() {
        Some(shape) => PageSize {
            width: shape.width,
            height: shape.height,
        },
        None => PageSize {
            width: 0,
            height: 0,
        },
    })
    .collect()
}

/// Whether pages are strips: most of the first dozen are.
fn is_strip(book: &Book) -> bool {
    let Book::Pictures(pictures) = book else {
        return false;
    };
    let some = sizes(book, 0..pictures.len().min(12));
    let known: Vec<&PageSize> = some.iter().filter(|s| s.width > 0).collect();
    let strips = known
        .iter()
        .filter(|s| f64::from(s.height) > f64::from(s.width) * STRIP)
        .count();
    !known.is_empty() && strips * 2 > known.len()
}

/// Open a part of a work.
#[tauri::command]
#[specta::specta]
pub async fn open_book(
    app: AppHandle,
    state: State<'_, AppState>,
    part: i32,
) -> Result<BookView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let id = i64::from(part);
    let repo = WorkRepository::new(&db);
    let work = repo.work_of(id).await.map_err(text)?;
    let work = work.ok_or("this is not something to read")?;
    let told = repo.work(work).await.map_err(text)?;
    let told = told.ok_or("this work is not in the catalogue any more")?;
    let parts = repo.parts(me, work).await.map_err(text)?;
    let this = parts
        .iter()
        .find(|p| p.id == id)
        .ok_or("this part is not in the catalogue any more")?;
    let path = match &this.file {
        Some(file) if Path::new(&file.path).exists() => PathBuf::from(&file.path),
        _ => super::offers::bring(&app, &told, this).await?,
    };
    let (before, after) = places::around(&parts, id);
    let begun = places::standing(this) == Standing::Begun;

    let started = Instant::now();
    let (number, open, strip) = tokio::task::spawn_blocking(move || {
        let (number, open) = room().desk.open(&path)?;
        let strip = is_strip(&open.book);
        Ok::<_, sinephile_reading::Refusal>((number, open, strip))
    })
    .await
    .map_err(text)?
    .map_err(text)?;
    let (pages, info, marks) = match &open.book {
        Book::Pictures(b) => {
            let marks = b.marks.iter().map(|m| BookMark {
                title: m.title.clone(),
                at: m.page as u32,
                part: 0,
                deep: 0,
            });
            (b.len() as u32, &b.info, marks.collect::<Vec<_>>())
        }
        Book::Words(b) => {
            let marks = b.chapters.iter().map(|c| BookMark {
                title: c.title.clone(),
                at: c.at as u32,
                part: c.part as u32,
                deep: c.deep,
            });
            (0, &b.info, marks.collect())
        }
    };
    let (words, chars) = match &open.book {
        Book::Words(b) => (
            b.parts
                .iter()
                .map(|p| WordPart {
                    start: p.start as u32,
                    chars: p.chars as u32,
                })
                .collect(),
            b.chars as u32,
        ),
        Book::Pictures(_) => (Vec::new(), 0),
    };
    tracing::info!(
        pages,
        words = words.len(),
        ms = started.elapsed().as_millis() as u32,
        "a book opened"
    );
    Ok(BookView {
        book: number,
        address: format!("http://page.localhost/book/{number}-{}/", room().stamp),
        part,
        work: work as i32,
        title: told.title.clone(),
        name: this.name.clone(),
        form: told.form.into(),
        pages,
        drawn: matches!(&open.book, Book::Pictures(b) if b.is_drawn()),
        right_to_left: match info.direction {
            Some(direction) => direction == Direction::RightToLeft,
            None => info.manga || told.form == Form::Manga,
        },
        strip: strip || told.form == Form::Webtoon,
        marks,
        words,
        chars,
        language: info.language.clone().or(told.language),
        at: match &this.place {
            Some(place) if begun => place.at.clamp(0, i64::from(u32::MAX)) as u32,
            _ => 0,
        },
        before: before.map(beside),
        after: after.map(beside),
    })
}

fn open(book: u32) -> Result<Arc<desk::Open>, String> {
    room()
        .desk
        .get(book)
        .ok_or("This book was closed.")?
        .map_err(text)
}

/// Every page's size, for laying out a strip and telling a double page from a single one. Pages still being unpacked
/// have none yet.
#[tauri::command]
#[specta::specta]
pub async fn book_sizes(book: u32) -> Result<Vec<PageSize>, String> {
    tokio::task::spawn_blocking(move || {
        let open = open(book)?;
        let pages = match &open.book {
            Book::Pictures(b) => b.len(),
            Book::Words(_) => 0,
        };
        Ok(sizes(&open.book, 0..pages))
    })
    .await
    .map_err(text)?
}

/// One part of a book of words, cleaned (`sinephile_reading::clean`): nothing in it runs, and nothing in it is fetched.
#[tauri::command]
#[specta::specta]
pub async fn book_part(book: u32, part: u32) -> Result<String, String> {
    tokio::task::spawn_blocking(move || match &open(book)?.book {
        Book::Words(b) => b
            .parts
            .get(part as usize)
            .map(|p| p.html.clone())
            .ok_or_else(|| "There is no such part.".into()),
        Book::Pictures(_) => Err("This book has no words.".into()),
    })
    .await
    .map_err(text)?
}

/// A panel, as shares of its page.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
pub struct BookPanel {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The panels of a page in reading order: the whole page alone where they are not certain.
#[tauri::command]
#[specta::specta]
pub async fn book_panels(
    book: u32,
    page: u32,
    right_to_left: bool,
) -> Result<Vec<BookPanel>, String> {
    tokio::task::spawn_blocking(move || {
        let direction = if right_to_left {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let panels = open(book)?.panels(page as usize, direction);
        Ok(panels
            .iter()
            .map(|p| BookPanel {
                x: p.x,
                y: p.y,
                width: p.width,
                height: p.height,
            })
            .collect())
    })
    .await
    .map_err(text)?
}

/// Keep the place, as pages turn.
#[tauri::command]
#[specta::specta]
pub async fn keep_book_place(
    state: State<'_, AppState>,
    part: i32,
    at: u32,
    of: u32,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    if is_private(me) {
        return Ok(());
    }
    places::keep_place(&db, me, i64::from(part), i64::from(at), i64::from(of))
        .await
        .map_err(text)
}

/// The book is put down, or its last page was read. Whether it is finished.
#[tauri::command]
#[specta::specta]
pub async fn put_book_down(
    app: AppHandle,
    state: State<'_, AppState>,
    part: i32,
    at: u32,
    of: u32,
    seconds: u32,
) -> Result<bool, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let place = Place {
        at: i64::from(at),
        of: i64::from(of),
        read_at: String::new(),
    };
    if is_private(me) {
        return Ok(of > 0 && at >= of);
    }
    let finished = places::put_down(&db, me, i64::from(part), &place, i64::from(seconds))
        .await
        .map_err(text)?;
    if finished {
        crate::commands::anilist::soon(&app, me);
    }
    let _ = app.emit("reading-changed", ());
    Ok(finished)
}

// ---- how somebody reads ------------------------------------------------------------

/// How one work is shown, where somebody chose: the rest is as the book suggests.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct ReaderLook {
    /// "single", "double", "strip" or "panels".
    pub mode: Option<String>,
    pub right_to_left: Option<bool>,
    /// "page", "width" or "height".
    pub fit: Option<String>,
    /// In double pages, the first stands alone.
    pub alone: Option<bool>,
}

/// How a book of words is set, for every one of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct ReaderType {
    /// "serif", "old", "sans" or "readable".
    pub face: String,
    /// Pixels.
    pub size: u8,
    /// Tenths of the size.
    pub leading: u8,
    /// Letters a line is about as wide as.
    pub measure: u8,
    /// "night", "dark", "sepia" or "paper".
    pub paper: String,
    /// "auto", "one", "two" columns, or "scroll".
    pub pages: String,
    pub justified: bool,
}

impl Default for ReaderType {
    fn default() -> Self {
        Self {
            face: "serif".into(),
            size: 20,
            leading: 16,
            measure: 66,
            paper: "dark".into(),
            pages: "auto".into(),
            justified: false,
        }
    }
}

const TYPE: &str = "reading.type";

fn look_key(work: i32) -> String {
    format!("reading.look.{work}")
}

async fn kept<T: for<'a> Deserialize<'a> + Default>(
    state: &AppState,
    key: &str,
) -> Result<T, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let kept = CredentialRepository::new(&db)
        .get(me, key)
        .await
        .map_err(text)?;
    Ok(kept
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

async fn keep(state: &AppState, key: &str, value: &impl Serialize) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let json = serde_json::to_string(value).map_err(text)?;
    CredentialRepository::new(&db)
        .set(me, key, &json)
        .await
        .map_err(text)
}

#[tauri::command]
#[specta::specta]
pub async fn reader_look(state: State<'_, AppState>, work: i32) -> Result<ReaderLook, String> {
    kept(&state, &look_key(work)).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_reader_look(
    state: State<'_, AppState>,
    work: i32,
    look: ReaderLook,
) -> Result<(), String> {
    keep(&state, &look_key(work), &look).await
}

#[tauri::command]
#[specta::specta]
pub async fn reader_type(state: State<'_, AppState>) -> Result<ReaderType, String> {
    kept(&state, TYPE).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_reader_type(state: State<'_, AppState>, set: ReaderType) -> Result<(), String> {
    keep(&state, TYPE, &set).await
}

// ---- pages and covers, by address ----------------------------------------------------

/// Answer `http://page.localhost/book/<number>-<stamp>/<page>?w=<width>` and `/cover/<file>-<size>`.
pub fn serve(app: &AppHandle, request: &Request<Vec<u8>>, answer: tauri::UriSchemeResponder) {
    let path = request.uri().path().to_owned();
    let width = request.uri().query().and_then(|q| {
        let w = q.split('&').find_map(|p| p.strip_prefix("w="))?;
        w.parse::<u32>().ok()
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let found = match path.split('/').collect::<Vec<_>>().as_slice() {
            ["", "book", book, page] => page_of(book, page, width).await,
            ["", "cover", file] => cover_of(&app, file).await,
            _ => None,
        };
        let respond = match found {
            Some(picture) => Response::builder()
                .header("Content-Type", picture.mime)
                .header("Cache-Control", "max-age=31536000, immutable")
                .header("X-Content-Type-Options", "nosniff")
                .body(picture.bytes),
            None => Response::builder().status(404).body(Vec::new()),
        };
        answer.respond(respond.unwrap_or_default());
    });
}

async fn page_of(book: &str, page: &str, width: Option<u32>) -> Option<Picture> {
    let (number, stamp) = book.split_once('-')?;
    let (number, page): (u32, usize) = (number.parse().ok()?, page.parse().ok()?);
    if stamp.parse::<u64>() != Ok(room().stamp) {
        return None;
    }
    let made = tokio::task::spawn_blocking(move || {
        let open = open(number).ok()?;
        match &open.book {
            Book::Pictures(b) => {
                let whole = b.page(page, width).ok()?;
                let shown = b.shape(page).flatten();
                match (width, shown) {
                    // Asked for much smaller than it is (the overview of a book's pages): made small here once, rather
                    // than two hundred whole pages being held by the page.
                    (Some(w), Some(shape)) if !b.is_drawn() && w * 3 < shape.width => {
                        let small =
                            cover::decoded(&whole.bytes).and_then(|p| cover::reduced(&p, w));
                        Some(small.map_or(whole, |bytes| Picture {
                            bytes,
                            mime: "image/jpeg",
                        }))
                    }
                    _ => Some(whole),
                }
            }
            Book::Words(b) => {
                let bytes = b.picture(page).ok()?;
                let mime = sinephile_reading::picture::mime(&bytes)?;
                Some(Picture { bytes, mime })
            }
        }
    });
    made.await.ok().flatten()
}

async fn cover_of(app: &AppHandle, file: &str) -> Option<Picture> {
    let (id, size) = file.split_once('-')?;
    let (id, size): (i64, i64) = (id.parse().ok()?, size.parse().ok()?);
    let wanted = PartFile {
        id,
        path: String::new(),
        size,
        fetched: false,
    };
    let bytes = match room().covers.kept(&wanted) {
        Some(kept) => kept?,
        None => {
            let db = app.state::<AppState>().db()?;
            let library = sinephile_persistence::repositories::LibraryRepository::new(&db);
            let path = library.file(id).await.ok()??.path;
            let file = PartFile { path, ..wanted };
            tokio::task::spawn_blocking(move || room().covers.of(&file))
                .await
                .ok()??
        }
    };
    Some(Picture {
        bytes,
        mime: "image/jpeg",
    })
}

// ---- in the background -----------------------------------------------------------------

/// The list of works is being asked for, or read about.
static ASKING: AtomicBool = AtomicBool::new(false);

/// What there is to read, from Wikidata and Wikipedia (ADR-0067, `sinephile_catalogue::works`): the list once a week,
/// and what each is about until every one is known. Then the files only their own names told of are looked for again.
pub(crate) async fn keep_works(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (Some(db), Some(dir)) = (state.db(), state.data_dir()) else {
        return;
    };
    if ASKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let limit = match state.effective_tier() {
        Tier::Modest => sinephile_catalogue::works::PER_RUN_MODEST,
        _ => usize::MAX,
    };
    let today = sinephile_taste::model::day_of(&sinephile_downloads::now_iso()).unwrap_or(0.0);
    let asked =
        sinephile_catalogue::works::at_launch(&db, &dir, state.http.clone(), today as i64, limit)
            .await;
    ASKING.store(false, Ordering::SeqCst);
    match asked {
        Ok(report) => {
            if report == sinephile_catalogue::works::Report::default() {
                return;
            }
            tracing::info!(
                ?report,
                memory_mb = sinephile_desktop::win::private_mb() as u32,
                "what there is to read"
            );
            if report.embedded > 0 {
                state.set_engine(crate::commands::assets::engine_for(&dir));
            }
        }
        Err(error) => {
            tracing::warn!(%error, "what there is to read stopped; the next check resumes")
        }
    }
    match books::index(&db).await {
        Ok(index) => match books::adopt(&db, &index).await {
            Ok(joined) if joined > 0 => {
                tracing::info!(joined, "books found their place in the catalogue");
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "books were not looked for again"),
        },
        Err(error) => tracing::warn!(%error, "the works were not read"),
    }
    changed(app);
}

/// Covers for every book here that has none yet, and none for those that are gone. After a scan, in the background, one
/// at a time: a shelf never waits for them, because each is made when it is first looked at.
pub(crate) fn make_covers(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(db) = app.state::<AppState>().db() else {
            return;
        };
        let Ok(files) = WorkRepository::new(&db).files().await else {
            return;
        };
        let files: Vec<PartFile> = files.into_iter().map(|(_, _, f)| f).collect();
        let _ = tokio::task::spawn_blocking(move || {
            let covers = &room().covers;
            covers.sweep(&files);
            for file in &files {
                if covers.kept(file).is_none() && Path::new(&file.path).exists() {
                    covers.of(file);
                }
            }
        })
        .await;
    });
}
