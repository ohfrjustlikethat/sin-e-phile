//! Live Channels (SPEC.md Phase 25). **Thin**: lists, guides, recordings and what to do about a channel that stops are
//! `sinephile_live`'s; this holds the person's sources, puts a channel on the one player, and tells the page.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use sinephile_library::probe::ffprobe;
use sinephile_live::answer::{Answer, BELIEVED};
use sinephile_live::archive;
use sinephile_live::bring::{self, Where};
use sinephile_live::check::{self, Far};
use sinephile_live::desk::{Desk, Event, Recorders, Tape};
use sinephile_live::fetch;
use sinephile_live::plays::{host, Play, Plays};
use sinephile_live::quality::Wish;
use sinephile_live::record::{self, Slot};
use sinephile_live::watch::{Do, Seen, Watching, Why};
use sinephile_persistence::repositories::live::{
    ChannelsAsked, ChannelsOf, LiveChannel, LiveProgramme, LiveRepository, LiveSource,
    NewRecording, Recording,
};
use sinephile_persistence::repositories::{LibraryRepository, ProfileRepository};
use sinephile_persistence::Db;
use sinephile_player::{Channel, Recorder};

use super::player;
use crate::state::AppState;

/// The size somebody chose for every channel, or none to leave it to the app (a profile's setting).
const HEIGHT: &str = "live.height";
/// What is on tonight: from now to this many seconds on.
const TONIGHT: i64 = 8 * 3600;

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(fetch::client);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Seconds since 1970, as the page has them.
fn second(t: i64) -> u32 {
    u32::try_from(t.max(0)).unwrap_or(u32::MAX)
}

fn db(state: &AppState) -> Result<Arc<Db>, String> {
    state
        .db()
        .ok_or_else(|| "the library is still opening".to_string())
}

// ------------------------------------------------------------------------------------------------ what the page sees

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LiveSourceView {
    pub id: i32,
    /// "address" | "file" | "account"
    pub kind: String,
    pub name: String,
    /// The guide the person gave, as it may be shown: one with a sign-in in it only by who it is.
    pub guide: Option<String>,
    pub channels: i32,
    /// How many streams the service allows at once, and when the subscription ends (seconds since 1970).
    pub at_once: Option<i32>,
    pub ends: Option<u32>,
    pub read_at: Option<u32>,
    pub guide_read_at: Option<u32>,
    /// Why the list, or its guide, could not be read the last time it was tried.
    pub trouble: Option<String>,
    pub guide_trouble: Option<String>,
    /// It is being read now.
    pub reading: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ProgrammeView {
    /// Seconds since 1970.
    pub start: u32,
    pub stop: u32,
    pub title: String,
    pub subtitle: Option<String>,
    pub about: Option<String>,
    pub category: Option<String>,
    pub year: Option<i32>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub new: bool,
    /// The catalogue's title it is.
    pub media_item_id: Option<i32>,
    /// It is over, or begun, and the service still has it.
    pub kept: bool,
    /// The recording asked for of it.
    pub recording: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LiveChannelView {
    pub id: i32,
    pub source_id: i32,
    pub number: Option<i32>,
    pub name: String,
    /// "4K" | "FHD" | "HD" | "SD"
    pub picture: Option<String>,
    pub category: Option<String>,
    pub country: Option<String>,
    pub has_logo: bool,
    /// Its list no longer has it.
    pub gone: bool,
    /// Why it did not answer, the last time it was asked and lately.
    pub dead: Option<String>,
    pub favourite: bool,
    pub kept_days: i32,
    pub now: Option<ProgrammeView>,
    pub next: Option<ProgrammeView>,
}

/// Which channels, in the page's words.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct LiveAsk {
    /// "all" | "favourites" | "recent"
    pub of: String,
    pub category: Option<String>,
    pub country: Option<String>,
    pub source_id: Option<i32>,
    /// Part of a channel's name, or of what is on.
    pub text: Option<String>,
    pub hide_dead: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LivePage {
    pub total: i32,
    pub from: i32,
    pub channels: Vec<LiveChannelView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LiveCount {
    /// What to ask for: a category as the list calls it, or a country by its two letters.
    pub of: String,
    pub count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LiveCounts {
    pub all: i32,
    pub favourites: i32,
    pub recent: i32,
    pub categories: Vec<LiveCount>,
    pub countries: Vec<LiveCount>,
    /// How many days back some service keeps what its channels showed, and how far on the guide goes.
    pub kept_days: i32,
    pub guide_until: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct GuideRow {
    pub channel_id: i32,
    pub programmes: Vec<ProgrammeView>,
}

fn small(n: Option<i64>) -> Option<i32> {
    n.and_then(|n| i32::try_from(n).ok())
}

fn programme(
    p: LiveProgramme,
    kept_days: i64,
    recordings: &[Recording],
    channel_id: i64,
    at: i64,
) -> ProgrammeView {
    let recording = recordings.iter().find(|r| {
        r.channel_id == Some(channel_id)
            && r.what.start <= p.start
            && p.start < r.what.stop
            && r.what.title == p.title
            && matches!(r.state.as_str(), "waiting" | "recording")
    });
    ProgrammeView {
        kept: p.start < at && p.start > at - kept_days * 86_400,
        recording: recording.map(|r| r.id as i32),
        start: second(p.start),
        stop: second(p.stop),
        title: p.title,
        subtitle: p.subtitle,
        about: p.about,
        category: p.category,
        year: small(p.year),
        season: small(p.season),
        episode: small(p.episode),
        new: p.new,
        media_item_id: p.media_item_id.map(|m| m as i32),
    }
}

/// What each of these channels shows between two moments, by channel.
async fn shown(
    db: &Db,
    channels: &[LiveChannel],
    from: i64,
    until: i64,
) -> Result<HashMap<i64, Vec<ProgrammeView>>, String> {
    let repo = LiveRepository::new(db);
    let recordings = repo.recordings().await.map_err(err)?;
    let at = now();
    let mut asked: HashMap<i64, HashSet<String>> = HashMap::new();
    for c in channels {
        if let Some(guide) = &c.guide_id {
            asked.entry(c.source_id).or_default().insert(guide.clone());
        }
    }
    let mut by_guide: HashMap<(i64, String), Vec<LiveProgramme>> = HashMap::new();
    for (source, guides) in asked {
        let guides: Vec<String> = guides.into_iter().collect();
        for p in repo
            .programmes(source, &guides, from, until)
            .await
            .map_err(err)?
        {
            by_guide
                .entry((source, p.guide_id.clone()))
                .or_default()
                .push(p);
        }
    }
    let of = |c: &LiveChannel| {
        let guide = c.guide_id.clone()?;
        let programmes = by_guide.get(&(c.source_id, guide))?;
        let views = programmes.iter().cloned();
        Some(
            views
                .map(|p| programme(p, c.kept_days, &recordings, c.id, at))
                .collect(),
        )
    };
    Ok(channels
        .iter()
        .map(|c| (c.id, of(c).unwrap_or_default()))
        .collect())
}

/// Channels with what is on them now and next.
async fn with_now(db: &Db, channels: Vec<LiveChannel>) -> Result<Vec<LiveChannelView>, String> {
    let at = now();
    let mut on = shown(db, &channels, at, at + 12 * 3600).await?;
    let view = |c: LiveChannel| {
        let mut programmes = on.remove(&c.id).unwrap_or_default().into_iter();
        let first = programmes.next();
        let playing = first.as_ref().is_some_and(|p| p.start <= second(at));
        let (now, next) = if playing {
            (first, programmes.next())
        } else {
            (None, first)
        };
        LiveChannelView {
            id: c.id as i32,
            source_id: c.source_id as i32,
            number: small(c.number),
            name: c.name,
            picture: c.picture,
            category: c.category,
            country: c.country,
            has_logo: c.logo.is_some(),
            gone: c.gone,
            dead: c.dead_at.filter(|d| *d > at - BELIEVED).and(c.dead_why),
            favourite: c.favourite,
            kept_days: c.kept_days as i32,
            now,
            next,
        }
    };
    Ok(channels.into_iter().map(view).collect())
}

fn asked(ask: &LiveAsk, me: i64) -> ChannelsAsked<'_> {
    ChannelsAsked {
        profile_id: me,
        of: match ask.of.as_str() {
            "favourites" => ChannelsOf::Favourites,
            "recent" => ChannelsOf::Recent,
            _ => ChannelsOf::All,
        },
        category: ask.category.as_deref(),
        country: ask.country.as_deref(),
        source_id: ask.source_id.map(i64::from),
        text: ask.text.as_deref(),
        now: now(),
        hide_dead_since: ask.hide_dead.then(|| now() - BELIEVED),
    }
}

// --------------------------------------------------------------------------------------------------------- playlists

/// Sources being read now.
static READING: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Default::default);

fn source_view(s: LiveSource) -> LiveSourceView {
    LiveSourceView {
        reading: READING.lock().expect("reading").contains(&s.id),
        guide: Where::guide(&s)
            .ok()
            .flatten()
            .map(|g| sinephile_player::quiet(&g)),
        id: s.id as i32,
        kind: s.kind,
        name: s.name,
        channels: s.channels as i32,
        at_once: small(s.at_once),
        ends: s.ends.map(second),
        read_at: s.read_at.map(second),
        guide_read_at: s.guide_read_at.map(second),
        trouble: s.trouble,
        guide_trouble: s.guide_trouble,
    }
}

#[tauri::command]
#[specta::specta]
pub async fn live_sources(state: State<'_, AppState>) -> Result<Vec<LiveSourceView>, String> {
    let db = db(&state)?;
    let sources = LiveRepository::new(&db).sources().await.map_err(err)?;
    Ok(sources.into_iter().map(source_view).collect())
}

/// Where a list is, as the person fills it in.
#[derive(Clone, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LivePlace {
    Address {
        address: String,
    },
    File {
        path: String,
    },
    Account {
        server: String,
        user: String,
        password: String,
    },
}

impl TryFrom<LivePlace> for Where {
    type Error = String;
    fn try_from(place: LivePlace) -> Result<Self, String> {
        Ok(match place {
            LivePlace::Address { address } => Where::typed(&address).map_err(err)?,
            LivePlace::File { path } => Where::File {
                path: path.trim().into(),
            },
            LivePlace::Account {
                server,
                user,
                password,
            } => Where::Account {
                server: server.trim().to_owned(),
                user: user.trim().to_owned(),
                password,
            },
        })
    }
}

/// Add a playlist: read it, keep it, and read its guide in the background. Its id.
#[tauri::command]
#[specta::specta]
pub async fn live_add(
    app: AppHandle,
    state: State<'_, AppState>,
    place: LivePlace,
    name: String,
    guide: Option<String>,
) -> Result<i32, String> {
    let db = db(&state)?;
    let place = Where::try_from(place)?;
    let read = bring::read(&CLIENT, &place).await.map_err(err)?;
    tracing::info!(
        from = %place.name(),
        channels = read.channels.len(),
        films = read.films,
        unusable = read.unusable,
        "a playlist was read"
    );
    let id = bring::add(&db, &place, &name, guide.as_deref(), read, now())
        .await
        .map_err(err)?;
    let _ = app.emit("live-changed", ());
    tauri::async_runtime::spawn(async move { refresh(&app, id, false).await });
    Ok(id as i32)
}

#[tauri::command]
#[specta::specta]
pub async fn live_rename(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
    name: String,
) -> Result<(), String> {
    let db = db(&state)?;
    let name = name.trim();
    if name.is_empty() {
        return Err("a playlist needs a name".into());
    }
    LiveRepository::new(&db)
        .rename_source(i64::from(id), name)
        .await
        .map_err(err)?;
    let _ = app.emit("live-changed", ());
    Ok(())
}

/// The address of its guide, or none to go by the one its list names.
#[tauri::command]
#[specta::specta]
pub async fn live_set_guide(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
    guide: Option<String>,
) -> Result<(), String> {
    let db = db(&state)?;
    let (clear, secret) = bring::guide_kept(guide.as_deref()).map_err(err)?;
    let repo = LiveRepository::new(&db);
    repo.set_guide(i64::from(id), clear.as_deref(), secret.as_deref())
        .await
        .map_err(err)?;
    let _ = app.emit("live-changed", ());
    tauri::async_runtime::spawn(async move { refresh(&app, i64::from(id), false).await });
    Ok(())
}

/// The address or the sign-in, entered again.
#[tauri::command]
#[specta::specta]
pub async fn live_sign_in_again(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
    place: LivePlace,
) -> Result<(), String> {
    let db = db(&state)?;
    let place = Where::try_from(place)?;
    let read = bring::read(&CLIENT, &place).await.map_err(err)?;
    let (address, secret) = place.kept().map_err(err)?;
    let repo = LiveRepository::new(&db);
    repo.move_source(i64::from(id), address.as_deref(), secret.as_deref())
        .await
        .map_err(err)?;
    bring::keep(&db, i64::from(id), read, now())
        .await
        .map_err(err)?;
    let _ = app.emit("live-changed", ());
    tauri::async_runtime::spawn(async move { refresh(&app, i64::from(id), false).await });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn live_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
) -> Result<(), String> {
    let db = db(&state)?;
    LiveRepository::new(&db)
        .remove_source(i64::from(id))
        .await
        .map_err(err)?;
    let _ = app.emit("live-changed", ());
    Ok(())
}

/// Read a list and its guide again now.
#[tauri::command]
#[specta::specta]
pub async fn live_refresh(app: AppHandle, id: i32) -> Result<(), String> {
    refresh(&app, i64::from(id), true).await;
    Ok(())
}

/// Choose a playlist file.
#[tauri::command]
#[specta::specta]
pub async fn live_pick_file(app: AppHandle) -> Option<String> {
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    let pick = move || {
        let choose = move || {
            super::library::picker::file(
                owner,
                "Choose a playlist",
                Some(("Playlists", "*.m3u;*.m3u8")),
            )
        };
        // Windows' dialogue wants a thread of its own, set up as it likes.
        std::thread::spawn(choose).join().unwrap_or(None)
    };
    tauri::async_runtime::spawn_blocking(pick)
        .await
        .ok()
        .flatten()
}

/// Read a source again: its list when `list`, its guide always, and look for the guide's films in the catalogue.
async fn refresh(app: &AppHandle, id: i64, list: bool) {
    if !READING.lock().expect("reading").insert(id) {
        return;
    }
    let _ = app.emit("live-changed", ());
    if let Err(error) = refresh_now(app, id, list).await {
        tracing::warn!(%error, source = id, "a playlist could not be refreshed");
    }
    READING.lock().expect("reading").remove(&id);
    let _ = app.emit("live-changed", ());
}

async fn refresh_now(app: &AppHandle, id: i64, list: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let db = db(&state)?;
    let repo = LiveRepository::new(&db);
    let find = || async {
        let sources = repo.sources().await.map_err(err)?;
        sources
            .into_iter()
            .find(|s| s.id == id)
            .ok_or("it was removed".to_owned())
    };
    let mut source = find().await?;
    if list {
        let again = async {
            let place = Where::of(&source)?;
            let read = bring::read(&CLIENT, &place).await?;
            bring::keep(&db, id, read, now()).await
        };
        if let Err(e) = again.await {
            repo.set_trouble(id, false, Some(&e.to_string()))
                .await
                .map_err(err)?;
            return Err(err(e));
        }
        source = find().await?;
    }
    let dir = crate::logging::data_dir().join("cache").join("guide");
    let began = Instant::now();
    match bring::guide(&db, &CLIENT, &source, &dir, now()).await {
        Ok(said) => {
            let placed = bring::place(&db, now()).await.map_err(err)?;
            tracing::info!(
                ?said,
                placed,
                seconds = began.elapsed().as_secs(),
                "a guide was read"
            );
        }
        Err(e) => repo
            .set_trouble(id, true, Some(&e.to_string()))
            .await
            .map_err(err)?,
    }
    Ok(())
}

/// Lists and guides kept current: looked at every ten minutes, read again when old (ADR-0054).
pub async fn keep_current(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        if let Some(db) = app.state::<AppState>().db() {
            let sources = LiveRepository::new(&db).sources().await.unwrap_or_default();
            for s in sources {
                let old = |at: Option<i64>| at.is_none_or(|at| now() - at > bring::OLD);
                if old(s.read_at) || old(s.guide_read_at) {
                    refresh(&app, s.id, old(s.read_at)).await;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}

// ---------------------------------------------------------------------------------------------- channels and the guide

#[tauri::command]
#[specta::specta]
pub async fn live_page(
    state: State<'_, AppState>,
    ask: LiveAsk,
    from: i32,
    count: i32,
) -> Result<LivePage, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let (total, channels) = LiveRepository::new(&db)
        .channels(
            &asked(&ask, me),
            i64::from(from.max(0)),
            i64::from(count.clamp(1, 200)),
        )
        .await
        .map_err(err)?;
    Ok(LivePage {
        total: total as i32,
        from,
        channels: with_now(&db, channels).await?,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn live_counts(state: State<'_, AppState>) -> Result<LiveCounts, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let c = LiveRepository::new(&db)
        .channel_counts(me)
        .await
        .map_err(err)?;
    let count = |(of, count): (String, i64)| LiveCount {
        of,
        count: count as i32,
    };
    Ok(LiveCounts {
        all: c.all as i32,
        favourites: c.favourites as i32,
        recent: c.recent as i32,
        categories: c.categories.into_iter().map(count).collect(),
        countries: c.countries.into_iter().map(count).collect(),
        kept_days: c.kept_days as i32,
        guide_until: c.guide_until.map(second),
    })
}

/// What some channels show between two moments (seconds since 1970).
#[tauri::command]
#[specta::specta]
pub async fn live_guide(
    state: State<'_, AppState>,
    channel_ids: Vec<i32>,
    from: u32,
    until: u32,
) -> Result<Vec<GuideRow>, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let repo = LiveRepository::new(&db);
    let mut channels = Vec::new();
    for id in channel_ids.into_iter().take(60) {
        channels.extend(repo.channel(me, i64::from(id)).await.map_err(err)?);
    }
    let mut on = shown(&db, &channels, i64::from(from), i64::from(until)).await?;
    let row = |c: &LiveChannel| GuideRow {
        channel_id: c.id as i32,
        programmes: on.remove(&c.id).unwrap_or_default(),
    };
    Ok(channels.iter().map(row).collect())
}

#[tauri::command]
#[specta::specta]
pub async fn live_channel(
    state: State<'_, AppState>,
    id: i32,
) -> Result<Option<LiveChannelView>, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let found = LiveRepository::new(&db)
        .channel(me, i64::from(id))
        .await
        .map_err(err)?;
    Ok(with_now(&db, found.into_iter().collect()).await?.pop())
}

/// The channel `step` places on from one, among those asked for, past any that do not answer; round to the start after
/// the last.
#[tauri::command]
#[specta::specta]
pub async fn live_beside(
    state: State<'_, AppState>,
    ask: LiveAsk,
    id: i32,
    step: i32,
) -> Result<Option<LiveChannelView>, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let repo = LiveRepository::new(&db);
    let mut asked = asked(&ask, me);
    asked.hide_dead_since = Some(now() - BELIEVED);
    let order: Vec<i64> = repo
        .channel_order(&asked)
        .await
        .map_err(err)?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    if order.is_empty() {
        return Ok(None);
    }
    let count = order.len() as i64;
    let to = match order.iter().position(|o| *o == i64::from(id)) {
        Some(at) => (at as i64 + i64::from(step)).rem_euclid(count),
        // The one it stands on is not among them (it is dead, or was found by a search): the first.
        None => 0,
    };
    let found = repo.channel(me, order[to as usize]).await.map_err(err)?;
    Ok(with_now(&db, found.into_iter().collect()).await?.pop())
}

/// Where a channel is among those asked for, from the first: a list opens with it in view.
#[tauri::command]
#[specta::specta]
pub async fn live_place(
    state: State<'_, AppState>,
    ask: LiveAsk,
    id: i32,
) -> Result<Option<i32>, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let order = LiveRepository::new(&db)
        .channel_order(&asked(&ask, me))
        .await
        .map_err(err)?;
    let at = order.iter().position(|(c, _)| *c == i64::from(id));
    Ok(at.map(|at| at as i32))
}

/// The channel a number typed on the remote names: its list's own number, or else its place in what is shown.
#[tauri::command]
#[specta::specta]
pub async fn live_number(
    state: State<'_, AppState>,
    ask: LiveAsk,
    number: i32,
) -> Result<Option<LiveChannelView>, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let repo = LiveRepository::new(&db);
    let order = repo.channel_order(&asked(&ask, me)).await.map_err(err)?;
    let wanted = i64::from(number);
    let numbered = order
        .iter()
        .find(|(_, n)| *n == Some(wanted))
        .map(|(id, _)| *id);
    let placed = || {
        order
            .get(usize::try_from(wanted - 1).ok()?)
            .map(|(id, _)| *id)
    };
    let Some(id) = numbered.or_else(placed) else {
        return Ok(None);
    };
    let found = repo.channel(me, id).await.map_err(err)?;
    Ok(with_now(&db, found.into_iter().collect()).await?.pop())
}

#[tauri::command]
#[specta::specta]
pub async fn live_favourite(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
    on: bool,
) -> Result<(), String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    LiveRepository::new(&db)
        .set_favourite(me, i64::from(id), on)
        .await
        .map_err(err)?;
    let _ = app.emit("live-changed", ());
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn live_order_favourites(
    state: State<'_, AppState>,
    ids: Vec<i32>,
) -> Result<(), String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let ids: Vec<i64> = ids.into_iter().map(i64::from).collect();
    LiveRepository::new(&db)
        .order_favourites(me, &ids)
        .await
        .map_err(err)
}

/// A channel's logo, when this profile chose artwork: it comes from wherever its list says.
#[tauri::command]
#[specta::specta]
pub async fn live_logo(state: State<'_, AppState>, id: i32) -> Result<Option<String>, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    if !super::artwork::artwork_chosen(&db, me).await {
        return Ok(None);
    }
    let found = LiveRepository::new(&db)
        .channel(me, i64::from(id))
        .await
        .map_err(err)?;
    let Some(logo) = found.and_then(|c| c.logo) else {
        return Ok(None);
    };
    Ok(super::artwork::cached_image(&state, &[logo]).await)
}

// ------------------------------------------------------------------------------------------------- watching a channel

/// A source's channels' addresses, and which reading of its list they came from.
type Unwrapped = (Option<i64>, Arc<Plays>);
/// Where each source's channels play from, unwrapped once for each reading of it.
static PLAYS: LazyLock<Mutex<HashMap<i64, Unwrapped>>> = LazyLock::new(Default::default);

async fn play_of(db: &Db, source: &LiveSource, channel: &LiveChannel) -> Result<Play, String> {
    let held = PLAYS.lock().expect("plays").get(&source.id).cloned();
    let plays = match held {
        Some((read_at, plays)) if read_at == source.read_at => plays,
        _ => {
            let plays = Arc::new(bring::plays(db, source.id).await.map_err(err)?);
            PLAYS
                .lock()
                .expect("plays")
                .insert(source.id, (source.read_at, plays.clone()));
            plays
        }
    };
    let play = plays.channels.get(&channel.known_by).cloned();
    play.ok_or_else(|| "Its playlist no longer has this channel.".into())
}

/// The channel on the player.
struct On {
    generation: u64,
    channel: LiveChannel,
    watching: Watching,
    /// The page's clock for it: what the player saw last.
    seen: LiveStateView,
}
static ON: Mutex<Option<On>> = Mutex::new(None);
/// What the line carried on the channel before, in bits a second.
static LINE: Mutex<Option<f64>> = Mutex::new(None);

/// The channel being watched, twice a second.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct LiveStateView {
    pub channel_id: i32,
    /// It has shown a picture since it was opened.
    pub started: bool,
    pub paused: bool,
    /// What can be watched, in the player's seconds, and where it is. `to` is the present.
    pub from: f64,
    pub to: f64,
    pub at: f64,
    /// The heights it is sent in, the best first; the one playing; the one asked for, or none when the app chooses.
    pub heights: Vec<i32>,
    pub height: Option<i32>,
    pub wanted: Option<i32>,
    /// It stopped, and is being opened again.
    pub again: bool,
    /// It is not coming, and why.
    pub gave_up: Option<String>,
}

/// What came of asking for a channel.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LiveOpened {
    /// The one recording that is in the way, by its title: this service allows one stream at a time.
    pub busy: Option<String>,
}

fn source_of(sources: Vec<LiveSource>, id: i64) -> Result<LiveSource, String> {
    sources
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "its playlist was removed".to_owned())
}

/// Watch a channel. A service that allows one stream at a time cannot also be recorded from, so a recording in the way
/// is said first; `anyway` opens it all the same.
#[tauri::command]
#[specta::specta]
pub async fn live_open(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
    anyway: bool,
) -> Result<LiveOpened, String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let repo = LiveRepository::new(&db);
    let channel = repo
        .channel(me, i64::from(id))
        .await
        .map_err(err)?
        .ok_or("that channel is gone")?;
    let source = source_of(repo.sources().await.map_err(err)?, channel.source_id)?;
    if !anyway {
        if let Some(busy) = in_the_way(&db, &source).await? {
            return Ok(LiveOpened { busy: Some(busy) });
        }
    }
    let play = play_of(&db, &source, &channel).await?;
    let height = ProfileRepository::new(&db)
        .setting(&format!("{HEIGHT}.{me}"))
        .await
        .ok()
        .flatten();
    let wish = Wish {
        height: height.and_then(|h| h.parse().ok()),
        screen: super::desktop::screen_height(&app),
    };
    tracing::info!(channel = %channel.name, from = %host(&play.address), "a channel is opened");
    let (rt, generation) = player::begin_channel(&app, &state).await?;
    tauri::async_runtime::spawn(watch(app, rt, generation, channel, play, wish));
    Ok(LiveOpened { busy: None })
}

/// The recordings running now, each with the source it is from.
async fn running(db: &Db) -> Result<Vec<(i64, String)>, String> {
    let repo = LiveRepository::new(db);
    let mut out = Vec::new();
    for r in repo.recordings().await.map_err(err)? {
        let Some(channel) = r.channel_id.filter(|_| r.state == "recording") else {
            continue;
        };
        if let Some(c) = repo.channel(0, channel).await.map_err(err)? {
            out.push((c.source_id, r.what.title));
        }
    }
    Ok(out)
}

/// The title of a recording that takes the last stream this source allows.
async fn in_the_way(db: &Db, source: &LiveSource) -> Result<Option<String>, String> {
    let Some(allowed) = source.at_once else {
        return Ok(None);
    };
    let mut its = running(db)
        .await?
        .into_iter()
        .filter(|(s, _)| *s == source.id);
    let first = its.next();
    let count = 1 + its.count() as i64;
    Ok(first.filter(|_| count >= allowed).map(|(_, title)| title))
}

/// One channel, from asking for it until something else is asked for.
async fn watch(
    app: AppHandle,
    rt: Arc<player::PlayerRuntime>,
    generation: u64,
    channel: LiveChannel,
    play: Play,
    wish: Wish,
) {
    let clock = Instant::now();
    let sizes = fetch::sizes(&CLIENT, &play).await;
    if !player::is_current(generation) {
        return;
    }
    let line = *LINE.lock().expect("line");
    let watching = Watching::new(sizes, wish, line, clock.elapsed().as_secs_f64());
    let seen = LiveStateView {
        channel_id: channel.id as i32,
        ..LiveStateView::default()
    };
    let load = |address: Option<&str>| load(&rt, generation, &play, address);
    let mut failed = load(watching.address());
    let id = channel.id;
    *ON.lock().expect("on") = Some(On {
        generation,
        channel,
        watching,
        seen,
    });
    let mut shown = false;
    let (mut again, mut tick) = (false, tokio::time::interval(Duration::from_millis(250)));
    loop {
        tick.tick().await;
        if !player::is_current(generation) {
            break;
        }
        let mut seen = look(&rt, clock.elapsed().as_secs_f64());
        seen.over |= failed.is_err();
        if seen.started && !shown {
            shown = true;
            again = false;
            rt.host.lock().expect("host").show();
            tracing::info!(
                ms = clock.elapsed().as_millis(),
                "the channel's first picture"
            );
            came(&app, id).await;
        }
        if seen.line > 0.0 && seen.waiting {
            *LINE.lock().expect("line") = Some(seen.line);
        }
        let what = {
            let mut on = ON.lock().expect("on");
            let Some(on) = on.as_mut().filter(|on| on.generation == generation) else {
                break;
            };
            on.watching.look(seen)
        };
        match what {
            Do::Nothing => {}
            Do::Open(size, why) => {
                tracing::info!(size, ?why, "the channel is opened again");
                again = why == Why::Stopped;
                shown = false;
                let address = {
                    let on = ON.lock().expect("on");
                    on.as_ref()
                        .and_then(|on| on.watching.address().map(str::to_owned))
                };
                failed = load(address.as_deref());
                if seen.paused {
                    let _ = rt.player.set_paused(false);
                }
                if why == Why::Full {
                    let _ = app.emit(
                        "live-notice",
                        "There was no more room to keep it paused, so it plays from now.",
                    );
                }
            }
            Do::Measure(size) => {
                let play = play.clone();
                tauri::async_runtime::spawn(async move {
                    measure(generation, &play, size, clock).await
                });
            }
            Do::GiveUp => {
                rt.host.lock().expect("host").hide();
                let _ = rt.player.stop();
                tell(
                    &app,
                    generation,
                    &seen,
                    false,
                    Some("It did not answer.".into()),
                );
                gave_up(&app, generation, id, &play, &seen).await;
                break;
            }
        }
        tell(&app, generation, &seen, again, None);
    }
}

fn load(
    rt: &player::PlayerRuntime,
    generation: u64,
    play: &Play,
    address: Option<&str>,
) -> Result<(), String> {
    let channel = channel(play, address.unwrap_or(&play.address));
    let cache = crate::logging::data_dir().join("cache").join("live");
    rt.player.load_channel(&channel, &cache).map_err(err)?;
    player::loaded(generation);
    Ok(())
}

/// How the player asks for one of a service's addresses.
pub(crate) fn channel<'a>(play: &'a Play, address: &'a str) -> Channel<'a> {
    Channel {
        address,
        user_agent: play.user_agent.as_deref(),
        referrer: play.referrer.as_deref(),
    }
}

/// The channel as `Watching` sees it.
fn look(rt: &player::PlayerRuntime, now: f64) -> Seen {
    let s = rt.player.state();
    let window = rt.player.window().unwrap_or_default();
    let (line, _) = rt.player.coming();
    let at = s.position.unwrap_or(0.0);
    Seen {
        now,
        started: s.started,
        paused: s.paused,
        waiting: s.stall.is_some(),
        over: rt.player.failed().is_some() || s.ended,
        at,
        end: window.to.max(at),
        line: line * 8.0,
        kept: window.bytes,
        free: super::downloads::free_disk() as f64,
    }
}

fn tell(app: &AppHandle, generation: u64, seen: &Seen, again: bool, gave_up: Option<String>) {
    let rt = app.state::<AppState>().player();
    let from = rt
        .and_then(|rt| rt.player.window())
        .map_or(seen.at, |w| w.from);
    let mut on = ON.lock().expect("on");
    let Some(on) = on.as_mut().filter(|on| on.generation == generation) else {
        return;
    };
    let heights = on.watching.sizes.iter().filter_map(|s| s.height);
    on.seen = LiveStateView {
        channel_id: on.channel.id as i32,
        started: seen.started,
        paused: seen.paused,
        from,
        to: seen.end,
        at: seen.at,
        heights: heights.map(|h| h as i32).collect(),
        height: on
            .watching
            .sizes
            .get(on.watching.size)
            .and_then(|s| s.height)
            .map(|h| h as i32),
        wanted: on.watching.wish.height.map(|h| h as i32),
        again,
        gave_up,
    };
    let _ = app.emit("live-state", on.seen.clone());
}

/// Its first picture: it is alive, and lately watched.
async fn came(app: &AppHandle, id: i64) {
    let state = app.state::<AppState>();
    let (Ok(db), Ok(me)) = (db(&state), state.profile().await) else {
        return;
    };
    let repo = LiveRepository::new(&db);
    let _ = repo.mark(id, None).await;
    if !super::profiles::is_private(me) {
        let _ = repo.watched(me, id, now()).await;
    }
}

/// It never showed a picture, or stopped for good: asked why, and marked (E5).
async fn gave_up(app: &AppHandle, generation: u64, id: i64, play: &Play, seen: &Seen) {
    let answer = fetch::answer(&CLIENT, play).await;
    // It answers, and the player could make nothing of it.
    let why = match answer.as_ref().and_then(Answer::why) {
        Some(why) => why,
        None if answer.is_some() => "It answered, but could not be played.".into(),
        None => "It did not answer.".into(),
    };
    tracing::info!(%why, "a channel was given up");
    let busy = answer.as_ref().is_some_and(Answer::busy);
    if let (false, Ok(db)) = (busy, db(&app.state::<AppState>())) {
        let _ = LiveRepository::new(&db).mark(id, Some((&why, now()))).await;
    }
    if player::is_current(generation) {
        tell(app, generation, seen, false, Some(why));
    }
    let _ = app.emit("live-changed", ());
}

async fn measure(generation: u64, play: &Play, size: usize, clock: Instant) {
    let wanted = {
        let on = ON.lock().expect("on");
        on.as_ref()
            .and_then(|on| on.watching.sizes.get(size).cloned())
    };
    let Some(wanted) = wanted else {
        return;
    };
    let line = fetch::line(&CLIENT, play, &wanted).await;
    tracing::debug!(?line, height = ?wanted.height, "the line was measured");
    if let (true, Some(on)) = (
        player::is_current(generation),
        ON.lock().expect("on").as_mut(),
    ) {
        on.watching.measured(clock.elapsed().as_secs_f64(), line);
    }
}

/// Go to a moment of what is kept (the player's seconds), or to the present.
#[tauri::command]
#[specta::specta]
pub async fn live_seek(state: State<'_, AppState>, to: Option<f64>) -> Result<(), String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let window = rt.player.window().ok_or("nothing of it has come yet")?;
    // A little before the end of what is here, or there would be nothing to play.
    let last = (window.to - 1.5).max(window.from);
    let to = to.map_or(last, |t| t.clamp(window.from, last));
    rt.player.seek_to(to).map_err(err)?;
    rt.player.set_paused(false).map_err(err)
}

/// Pause it, with its picture on the screen, or go on.
#[tauri::command]
#[specta::specta]
pub async fn live_pause(state: State<'_, AppState>, paused: bool) -> Result<(), String> {
    state
        .player()
        .ok_or("nothing is playing")?
        .player
        .set_paused(paused)
        .map_err(err)
}

/// The size to play channels in from now on; none leaves it to the app.
#[tauri::command]
#[specta::specta]
pub async fn live_quality(state: State<'_, AppState>, height: Option<u32>) -> Result<(), String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let kept = height.map_or(String::new(), |h| h.to_string());
    let settings = ProfileRepository::new(&db);
    settings
        .set_setting(&format!("{HEIGHT}.{me}"), &kept)
        .await
        .map_err(err)?;
    if let Some(on) = ON.lock().expect("on").as_mut() {
        on.watching.choose(height);
    }
    Ok(())
}

/// How far the asking of a list is.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
pub struct LiveCheckView {
    pub done: i32,
    pub all: i32,
    pub dead: i32,
    /// It has ended, or was stopped.
    pub over: bool,
}

/// How many streams of each source are being watched or recorded: what is asked of a service must fit beside them.
async fn used(db: &Db) -> Result<HashMap<i64, i64>, String> {
    let mut out: HashMap<i64, i64> = HashMap::new();
    for (source, _) in running(db).await? {
        *out.entry(source).or_default() += 1;
    }
    let watched = {
        let on = ON.lock().expect("on");
        on.as_ref()
            .filter(|on| player::is_current(on.generation))
            .map(|on| on.channel.source_id)
    };
    if let Some(source) = watched {
        *out.entry(source).or_default() += 1;
    }
    Ok(out)
}

/// Ask one channel whether it is there. Why it is not, when it is not.
#[tauri::command]
#[specta::specta]
pub async fn live_check_one(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
) -> Result<Option<String>, String> {
    let db = db(&state)?;
    let far = check::check(
        &db,
        &CLIENT,
        &[i64::from(id)],
        &used(&db).await?,
        now(),
        |_| true,
    )
    .await
    .map_err(err)?;
    let _ = app.emit("live-changed", ());
    let channel = LiveRepository::new(&db)
        .channel(0, i64::from(id))
        .await
        .map_err(err)?;
    Ok(channel.filter(|_| far.dead > 0).and_then(|c| c.dead_why))
}

/// Somebody asked for the checking to stop.
static ENOUGH: AtomicBool = AtomicBool::new(false);
static CHECKING: AtomicBool = AtomicBool::new(false);

/// Ask every channel there is of what is asked for, in the background: `live-checking` says how far it is.
#[tauri::command]
#[specta::specta]
pub async fn live_check(
    app: AppHandle,
    state: State<'_, AppState>,
    ask: LiveAsk,
) -> Result<(), String> {
    let db = db(&state)?;
    let me = state.profile().await?;
    let order = LiveRepository::new(&db)
        .channel_order(&asked(&ask, me))
        .await
        .map_err(err)?;
    let ids: Vec<i64> = order.into_iter().map(|(id, _)| id).collect();
    if CHECKING.swap(true, Ordering::SeqCst) {
        return Err("the channels are being checked already".into());
    }
    ENOUGH.store(false, Ordering::SeqCst);
    tauri::async_runtime::spawn(async move {
        let tell = |far: Far, over: bool| {
            let view = LiveCheckView {
                done: far.done as i32,
                all: far.all as i32,
                dead: far.dead as i32,
                over,
            };
            let _ = app.emit("live-checking", view);
        };
        let used = used(&db).await.unwrap_or_default();
        let mut told = Instant::now();
        let done = check::check(&db, &CLIENT, &ids, &used, now(), |far| {
            if told.elapsed() > Duration::from_millis(400) {
                told = Instant::now();
                tell(far, false);
            }
            !ENOUGH.load(Ordering::SeqCst)
        });
        let far = done.await.unwrap_or_else(|error| {
            tracing::warn!(%error, "the channels could not be checked");
            Far::default()
        });
        CHECKING.store(false, Ordering::SeqCst);
        tracing::info!(?far, "the channels were checked");
        tell(far, true);
        let _ = app.emit("live-changed", ());
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn live_check_stop() {
    ENOUGH.store(true, Ordering::SeqCst);
}

// ----------------------------------------------------------------------------------------------- what is over, watched

/// What is asked of the player for a programme that is over: never its address, which has the sign-in in it.
pub const ARCHIVE: &str = "live-archive://";

/// The address of a programme that is over, from `live-archive://<channel>/<start>/<stop>`. `None` when it is not one.
pub(crate) async fn archived(state: &AppState, target: &str) -> Result<Option<Play>, String> {
    let Some(rest) = target.strip_prefix(ARCHIVE) else {
        return Ok(None);
    };
    let parts: Vec<i64> = rest.split('/').filter_map(|p| p.parse().ok()).collect();
    let [channel, start, stop] = parts[..] else {
        return Err("that programme is not there".into());
    };
    let db = db(state)?;
    let repo = LiveRepository::new(&db);
    let channel = repo
        .channel(0, channel)
        .await
        .map_err(err)?
        .ok_or("that channel is gone")?;
    let source = source_of(repo.sources().await.map_err(err)?, channel.source_id)?;
    let mut play = play_of(&db, &source, &channel).await?;
    let catchup = play
        .catchup
        .clone()
        .ok_or("the service does not keep what this channel showed")?;
    let when = archive::When {
        start,
        stop,
        now: now(),
    };
    if !archive::kept(&catchup, start, now()) {
        return Err("the service no longer has it".into());
    }
    play.address = archive::address(&play.address, &catchup, when)
        .ok_or("the service keeps it in a way not known here")?;
    Ok(Some(play))
}

/// A film on a channel was watched for a while: counted like one watched from anywhere else. `played` is seconds of it,
/// by the programme's own start.
#[tauri::command]
#[specta::specta]
pub async fn live_watched(
    app: AppHandle,
    state: State<'_, AppState>,
    channel_id: i32,
    start: u32,
    played: f64,
) -> Result<(), String> {
    let db = db(&state)?;
    let repo = LiveRepository::new(&db);
    let Some(channel) = repo.channel(0, i64::from(channel_id)).await.map_err(err)? else {
        return Ok(());
    };
    let Some(guide) = channel.guide_id else {
        return Ok(());
    };
    let start = i64::from(start);
    let programmes = repo
        .programmes(channel.source_id, &[guide], start, start + 1)
        .await
        .map_err(err)?;
    let Some(p) = programmes.into_iter().find(|p| p.start == start) else {
        return Ok(());
    };
    let Some(id) = bring::title_of(&db, &p).await.map_err(err)? else {
        return Ok(());
    };
    let long = (p.stop - p.start) as f64;
    let at = ((now() - p.start) as f64).min(long);
    super::playback::end_viewing(app, state, id as i32, played, at, Some(long)).await
}

// -------------------------------------------------------------------------------------------------------- recordings

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RecordingView {
    pub id: i32,
    pub channel_id: Option<i32>,
    pub channel: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub start: u32,
    pub stop: u32,
    /// "waiting" | "recording" | "done" | "short" | "missed" | "failed"
    pub state: String,
    pub why: Option<String>,
    pub files: Vec<String>,
    pub bytes: f64,
    pub media_item_id: Option<i32>,
}

/// A recording asked for, and what may go wrong with it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RecordingAsked {
    pub id: i32,
    pub warning: Option<String>,
}

struct Studio;
struct Reel(Recorder);

impl Tape for Reel {
    fn seconds(&self) -> f64 {
        self.0.seconds()
    }
    fn over(&self) -> bool {
        self.0.over()
    }
    fn finish(self: Box<Self>) {
        self.0.finish();
    }
}

impl Recorders for Studio {
    fn start(&self, play: &Play, into: &Path) -> Result<Box<dyn Tape>, String> {
        let made = Recorder::start(
            &sinephile_player::dll_path(),
            &channel(play, &play.address),
            into,
        );
        made.map(|r| Box::new(Reel(r)) as Box<dyn Tape>)
            .map_err(err)
    }
}

static DESK: tokio::sync::Mutex<Option<Desk>> = tokio::sync::Mutex::const_new(None);

fn recordings_dir() -> PathBuf {
    crate::logging::data_dir().join("Recordings")
}

/// The recordings, looked at every second.
pub async fn recordings_loop(app: AppHandle) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        let Some(db) = app.state::<AppState>().db() else {
            continue;
        };
        let mut desk = DESK.lock().await;
        let desk = desk.get_or_insert_with(|| {
            Desk::new(recordings_dir(), CLIENT.clone(), Arc::new(Studio), ffprobe)
        });
        let events = match desk.look(&db, now()).await {
            Ok(events) => events,
            Err(error) => {
                tracing::warn!(%error, "the recordings could not be looked at");
                continue;
            }
        };
        let running = desk.channels().len();
        super::desktop::recording(running > 0);
        if !events.is_empty() {
            tell_of(&app, &db, events).await;
        } else if running > 0 {
            let _ = app.emit("live-recordings", ());
        }
        look_ahead(&db).await;
    }
}

/// How many recordings are running or due before long: they keep the app open.
pub(crate) async fn recordings_due(db: &Db) -> usize {
    let all = LiveRepository::new(db)
        .recordings()
        .await
        .unwrap_or_default();
    let soon = now() + sinephile_downloads::closing::DUE;
    all.iter()
        .filter(|r| r.state == "recording" || (r.state == "waiting" && r.what.start < soon))
        .count()
}

async fn tell_of(app: &AppHandle, db: &Db, events: Vec<Event>) {
    let repo = LiveRepository::new(db);
    for event in events {
        let (Event::Started(id) | Event::Finished(id) | Event::Lost(id)) = event;
        let Ok(Some(r)) = repo.recording(id).await else {
            continue;
        };
        tracing::info!(?event, state = %r.state, why = ?r.why, "a recording");
        let title = &r.what.title;
        let line = match (&event, r.why.as_deref()) {
            (Event::Started(_), _) => format!("Recording {title} on {}.", r.channel),
            (Event::Finished(_), None) => format!("{title} is recorded, and in your library."),
            (Event::Finished(_), Some(why)) => {
                format!("{title} is recorded, but not all of it. {why}")
            }
            (Event::Lost(_), why) => {
                format!("{title} was not recorded. {}", why.unwrap_or_default())
            }
        };
        if !matches!(event, Event::Started(_)) {
            let xml = sinephile_desktop::toast::xml("Recording", &line);
            super::desktop::notify_if_away(app, xml);
            let _ = app.emit("library-changed", 0);
        }
        let _ = app.emit("live-notice", line);
    }
    let _ = app.emit("live-recordings", ());
    let _ = app.emit("live-changed", ());
}

/// A PC that is asleep is woken for the next recording, a minute early; and the tray says that something waits.
async fn look_ahead(db: &Db) {
    static ASKED: Mutex<Option<i64>> = Mutex::new(None);
    let recordings = LiveRepository::new(db)
        .recordings()
        .await
        .unwrap_or_default();
    let waiting = recordings
        .iter()
        .filter(|r| r.state == "waiting" && r.what.start > now());
    let next = waiting.map(|r| r.what.start).min();
    let changed = {
        let mut asked = ASKED.lock().expect("asked");
        std::mem::replace(&mut *asked, next) != next
    };
    if changed {
        super::desktop::wake_at(next.map(|t| t - 60));
    }
    super::closing::tray_recordings(recordings_due(db).await);
}

/// Record a programme (by its start), or from now for an hour when the guide says nothing.
#[tauri::command]
#[specta::specta]
pub async fn live_record(
    app: AppHandle,
    state: State<'_, AppState>,
    channel_id: i32,
    start: Option<u32>,
) -> Result<RecordingAsked, String> {
    let db = db(&state)?;
    let repo = LiveRepository::new(&db);
    let channel = repo
        .channel(0, i64::from(channel_id))
        .await
        .map_err(err)?
        .ok_or("that channel is gone")?;
    let at = now();
    let wanted = start.map_or(at, i64::from);
    let programme = match &channel.guide_id {
        Some(guide) => {
            let some = repo
                .programmes(
                    channel.source_id,
                    std::slice::from_ref(guide),
                    wanted,
                    wanted + 1,
                )
                .await
                .map_err(err)?;
            some.into_iter().find(|p| p.start <= wanted)
        }
        None => None,
    };
    let what = match programme {
        Some(p) => {
            let slot = Slot::around(p.start, p.stop);
            NewRecording {
                channel_id: channel.id,
                start: slot.start.max(at),
                stop: slot.stop,
                title: p.title,
                subtitle: p.subtitle,
                category: p.category,
                year: p.year,
                season: p.season,
                episode: p.episode,
                media_item_id: p.media_item_id,
            }
        }
        None => NewRecording {
            channel_id: channel.id,
            title: channel.name.clone(),
            start: at,
            stop: at + 3600,
            ..NewRecording::default()
        },
    };
    if what.stop <= at {
        return Err("it is over".into());
    }
    let warning = conflict(&db, &channel, &what).await?;
    let id = repo.add_recording(&what).await.map_err(err)?;
    let _ = app.emit("live-recordings", ());
    let _ = app.emit("live-changed", ());
    Ok(RecordingAsked {
        id: id as i32,
        warning,
    })
}

/// Why it may not work: the service allows fewer streams at once than would be running.
async fn conflict(
    db: &Db,
    channel: &LiveChannel,
    new: &NewRecording,
) -> Result<Option<String>, String> {
    let repo = LiveRepository::new(db);
    let source = source_of(repo.sources().await.map_err(err)?, channel.source_id)?;
    let Some(allowed) = source.at_once.filter(|n| *n > 0) else {
        return Ok(None);
    };
    let mut others = Vec::new();
    for r in repo.recordings().await.map_err(err)? {
        if !matches!(r.state.as_str(), "waiting" | "recording") {
            continue;
        }
        let Some(id) = r.channel_id else { continue };
        if repo
            .channel(0, id)
            .await
            .map_err(err)?
            .is_some_and(|c| c.source_id == source.id)
        {
            others.push(Slot {
                start: r.what.start,
                stop: r.what.stop,
            });
        }
    }
    let running = record::at_once(
        Slot {
            start: new.start,
            stop: new.stop,
        },
        &others,
    ) as i64;
    Ok(if running > allowed {
        Some(format!(
            "{} allows {allowed} at a time, and {running} would be recording at once.",
            source.name
        ))
    } else if running == allowed {
        Some(format!("{} allows {allowed} at a time, so nothing else of it can be watched while this records.", source.name))
    } else {
        None
    })
}

#[tauri::command]
#[specta::specta]
pub async fn live_recordings(state: State<'_, AppState>) -> Result<Vec<RecordingView>, String> {
    let db = db(&state)?;
    let all = LiveRepository::new(&db).recordings().await.map_err(err)?;
    let view = |r: Recording| RecordingView {
        id: r.id as i32,
        channel_id: r.channel_id.map(|c| c as i32),
        channel: r.channel,
        title: r.what.title,
        subtitle: r.what.subtitle,
        season: small(r.what.season),
        episode: small(r.what.episode),
        start: second(r.what.start),
        stop: second(r.what.stop),
        state: r.state,
        why: r.why,
        files: r.files,
        bytes: r.bytes as f64,
        media_item_id: r.what.media_item_id.map(|m| m as i32),
    };
    Ok(all.into_iter().map(view).collect())
}

/// Stop one that is running, keeping what there is of it; one that has not begun is taken off the list.
#[tauri::command]
#[specta::specta]
pub async fn live_stop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
) -> Result<(), String> {
    let db = db(&state)?;
    let repo = LiveRepository::new(&db);
    let Some(r) = repo.recording(i64::from(id)).await.map_err(err)? else {
        return Ok(());
    };
    if r.state == "waiting" {
        repo.remove_recording(r.id).await.map_err(err)?;
    } else {
        repo.move_recording(r.id, r.what.start, now().max(r.what.start + 1))
            .await
            .map_err(err)?;
    }
    let _ = app.emit("live-recordings", ());
    let _ = app.emit("live-changed", ());
    Ok(())
}

/// Take a recording off the list, and to the Recycle Bin with its files when asked.
#[tauri::command]
#[specta::specta]
pub async fn live_remove_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i32,
    delete_files: bool,
) -> Result<(), String> {
    let db = db(&state)?;
    let repo = LiveRepository::new(&db);
    let Some(r) = repo.recording(i64::from(id)).await.map_err(err)? else {
        return Ok(());
    };
    if let Some(desk) = DESK.lock().await.as_mut() {
        desk.drop_one(r.id).await;
    }
    if delete_files {
        let library = LibraryRepository::new(&db);
        for file in r.files.iter().filter(|f| Path::new(f).exists()) {
            sinephile_desktop::win::recycle(Path::new(file)).map_err(|e| e.message())?;
            if let Some(known) = library.file_by_path(file).await.map_err(err)? {
                library.delete_file(known.id).await.map_err(err)?;
            }
        }
        let _ = app.emit("library-changed", 0);
    }
    repo.remove_recording(r.id).await.map_err(err)?;
    let _ = app.emit("live-recordings", ());
    let _ = app.emit("live-changed", ());
    Ok(())
}

/// The app is closing: the files being written are finished.
pub(crate) fn close() {
    if let Ok(mut desk) = DESK.try_lock() {
        if let Some(desk) = desk.as_mut() {
            desk.close();
        }
    }
}

// ------------------------------------------------------------------------------------------------------- on tonight

/// A film or a show of the catalogue's that is on one of the person's channels.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct OnTonight {
    pub card: super::home::HomeCard,
    pub channel_id: i32,
    pub channel: String,
    pub start: u32,
    pub stop: u32,
}

/// What is on in the next hours that this person would like most.
#[tauri::command]
#[specta::specta]
pub async fn live_tonight(state: State<'_, AppState>) -> Result<Vec<OnTonight>, String> {
    let db = db(&state)?;
    let at = now();
    let on = LiveRepository::new(&db)
        .on_air(at, at + TONIGHT)
        .await
        .map_err(err)?;
    let mut first: HashMap<i64, _> = HashMap::new();
    for o in on {
        // One that is nearly over is not something to turn on.
        if (at - o.start) * 3 > o.stop - o.start {
            continue;
        }
        first.entry(o.media_item_id).or_insert(o);
    }
    let mut ids: Vec<i64> = first.keys().copied().collect();
    ids.sort_unstable();
    let ranked = super::home::liked_of(&state, &ids, 20).await?;
    let on = |card: super::home::HomeCard| {
        let o = first.get(&i64::from(card.id))?;
        Some(OnTonight {
            channel_id: o.channel_id as i32,
            channel: o.channel.clone(),
            start: second(o.start),
            stop: second(o.stop),
            card,
        })
    };
    Ok(ranked.into_iter().filter_map(on).collect())
}
