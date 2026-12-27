//! Watching with a friend (Phase 27, ADR-0071), wiring only: `crates/together` holds the room, its line and its rules.
//!
//! The room looks at the player here through [`Here`], and presses its buttons. What a friend must be told of the film
//! (its IMDb id, and for an episode its show's with the season and the number) is looked up once it plays ([`opened`]).

use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sinephile_cast::router::{self, Opening};
use sinephile_persistence::model::IdSource;
use sinephile_persistence::repositories::{
    catalogue::CatalogueRepository, episodes::EpisodeRepository, media::MediaRepository,
    profiles::ProfileRepository,
};
use sinephile_persistence::Db;
use sinephile_together::code::{relay, Invite};
use sinephile_together::room::{self, Film, Phase, Room, Screen, View};
use sinephile_together::step::{Act, Deck};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The room this PC is in.
struct Held {
    turn: u64,
    room: Arc<Room>,
    leading: bool,
    code: Option<String>,
    outside: Option<String>,
    door: Option<Opening>,
}
static ROOM: Mutex<Option<Held>> = Mutex::new(None);
static TURNS: AtomicU64 = AtomicU64::new(0);

/// What the player here has open, as a room names it: `None` for nothing, and for a file no title was found for.
static OPEN: Mutex<Option<Film>> = Mutex::new(None);

pub(crate) fn is_on() -> bool {
    ROOM.lock().expect("room").is_some()
}

/// The app's player, as the room sees it.
struct Here(AppHandle);

impl Screen for Here {
    fn deck(&self, film: &Film) -> Option<Deck> {
        let open = OPEN.lock().expect("open").clone()?;
        if !open.same(film) || super::cast::is_on() {
            return None;
        }
        let s = self.0.state::<AppState>().player()?.player.state();
        (s.started && !s.ended && !s.idle).then_some(Deck {
            at: s.position?,
            paused: s.paused,
            // Going somewhere is not playing either: over a slow line it takes a while.
            stalled: s.stall.is_some() || s.seeking,
            speed: s.speed,
        })
    }
    fn act(&self, act: Act) {
        let Some(rt) = self.0.state::<AppState>().player() else {
            return;
        };
        let done = match act {
            Act::Pause(p) => rt.player.set_paused(p),
            Act::Seek(to) => rt.player.seek_to(to),
            Act::Speed(s) => rt.player.set_speed(s),
        };
        if let Err(error) = done {
            tracing::warn!(%error, ?act, "the room's wish was not carried out");
        }
    }
}

/// The film plays: a friend can be told what it is. `length` is this copy's.
pub(crate) async fn opened(state: &AppState, item: Option<i64>, length: Option<f64>) {
    let film = match (state.db(), item) {
        (Some(db), Some(item)) => name_of(&db, item, length).await,
        _ => None,
    };
    *OPEN.lock().expect("open") = film.clone();
    let leading = {
        let room = ROOM.lock().expect("room");
        room.as_ref().filter(|r| r.leading).map(|r| r.room.clone())
    };
    if let Some(room) = leading {
        room.film(film).await;
    }
}

/// Nothing is open here that a room could keep in step: another film is being opened, or this one is left.
pub(crate) fn closed() {
    *OPEN.lock().expect("open") = None;
}

async fn name_of(db: &Db, item: i64, length: Option<f64>) -> Option<Film> {
    let media = MediaRepository::new(db);
    let mut title = media.by_id(item).await.ok()??;
    let placed = EpisodeRepository::new(db).placement(item).await.ok()?;
    let (mut season, mut episode) = (None, None);
    if let Some((show, s, e)) = placed {
        (season, episode) = (Some(u32::try_from(s?).ok()?), Some(u32::try_from(e?).ok()?));
        title = media.by_id(show).await.ok()??;
    }
    let known = CatalogueRepository::new(db).imdb_for_ids(&[title.id]).await;
    let number = *known.ok()?.get(&title.id)?;
    Some(Film {
        imdb: format!("tt{number:07}"),
        season,
        episode,
        title: title.primary_title,
        year: title.release_year.map(|y| y as i32),
        length,
    })
}

/// The same film in the catalogue here.
async fn find(db: &Db, film: &Film) -> Option<i64> {
    let number: u32 = film.imdb.strip_prefix("tt")?.parse().ok()?;
    let ids = CatalogueRepository::new(db).ids_for_imdb(&[number]).await;
    let id = *ids.ok()?.get(&number)?;
    let (Some(season), Some(episode)) = (film.season, film.episode) else {
        return Some(id);
    };
    let found = EpisodeRepository::new(db)
        .resolve_seasonal(id, IdSource::Imdb, season.into(), episode.into())
        .await;
    Some(found.ok()??.episode_id)
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RoomPerson {
    pub id: i32,
    pub name: String,
    pub watching: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RoomLine {
    pub name: String,
    pub text: String,
    pub mine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RoomFilm {
    /// The film's name, or the show's.
    pub title: String,
    pub year: Option<i32>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub length: Option<f64>,
    /// The film or episode in the catalogue here; none when it does not have it.
    pub item: Option<i32>,
}

/// A room, for the page.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RoomView {
    pub leading: bool,
    /// `calling`, `in`, `lost` or `over`.
    pub phase: String,
    /// Why it is over.
    pub why: Option<String>,
    pub me: i32,
    pub people: Vec<RoomPerson>,
    pub film: Option<RoomFilm>,
    pub waiting_for: Vec<String>,
    pub said: Vec<RoomLine>,
    pub apart: Option<f64>,
    /// What lets a friend in.
    pub code: Option<String>,
    /// Why a friend outside this home cannot come, when they cannot.
    pub outside: Option<String>,
}

fn shown(v: &View, held: Option<(Option<String>, Option<String>)>, item: Option<i64>) -> RoomView {
    let (code, outside) = held.unwrap_or_default();
    let (phase, why) = match &v.phase {
        Phase::Calling => ("calling", None),
        Phase::In => ("in", None),
        Phase::Lost => ("lost", None),
        Phase::Over(why) => ("over", Some(why.clone())),
    };
    let person = |p: &room::Person| RoomPerson {
        id: p.id as i32,
        name: p.name.clone(),
        watching: p.watching,
    };
    let line = |l: &room::Line| RoomLine {
        name: l.name.clone(),
        text: l.text.clone(),
        mine: l.mine,
    };
    let film = |f: &Film| RoomFilm {
        title: f.title.clone(),
        year: f.year,
        season: f.season.map(|s| s as i32),
        episode: f.episode.map(|e| e as i32),
        length: f.length,
        item: item.map(|i| i as i32),
    };
    RoomView {
        leading: v.leading,
        phase: phase.into(),
        why,
        me: v.me as i32,
        people: v.people.iter().map(person).collect(),
        film: v.film.as_ref().map(film),
        waiting_for: v.waiting_for.clone(),
        said: v.said.iter().map(line).collect(),
        apart: v.apart,
        code,
        // A relay that answers is a way in.
        outside: outside.filter(|_| v.relay != Some(true)),
    }
}

/// The page told of every change, the router's door kept open, and everything put away when the room is over.
async fn keep(app: AppHandle, turn: u64) {
    let of = |turn: u64| {
        let room = ROOM.lock().expect("room");
        room.as_ref().filter(|r| r.turn == turn).map(|r| {
            (
                r.room.view.clone(),
                (r.code.clone(), r.outside.clone()),
                r.door.clone(),
            )
        })
    };
    let Some((mut view, words, door)) = of(turn) else {
        return;
    };
    // Four hours at a time (`router`): asked for again well before.
    let mut again = tokio::time::interval(Duration::from_secs(90 * 60));
    again.tick().await;
    let mut found: Option<(Film, Option<i64>)> = None;
    loop {
        let v = view.borrow_and_update().clone();
        if let Some(film) = v
            .film
            .as_ref()
            .filter(|f| found.as_ref().is_none_or(|(b, _)| b != *f))
        {
            let item = match app.state::<AppState>().db() {
                Some(db) => find(&db, film).await,
                None => None,
            };
            found = Some((film.clone(), item));
        }
        let item = found.as_ref().and_then(|(_, item)| *item);
        let over = matches!(v.phase, Phase::Over(_));
        if over {
            let mut room = ROOM.lock().expect("room");
            if room.as_ref().is_some_and(|r| r.turn == turn) {
                *room = None;
            }
        }
        let _ = app.emit("together", shown(&v, Some(words.clone()), item));
        if over {
            break;
        }
        tokio::select! {
            changed = view.changed() => if changed.is_err() { break },
            _ = again.tick() => if let Some(door) = &door { door.renew().await; },
        }
    }
    if let Some(door) = door {
        door.close().await;
    }
}

fn hold(app: &AppHandle, held: Held) {
    let turn = held.turn;
    *ROOM.lock().expect("room") = Some(held);
    tauri::async_runtime::spawn(keep(app.clone(), turn));
}

/// What a room must not begin over.
async fn may(state: &AppState) -> Result<Arc<Db>, String> {
    if let Some(screen) = super::cast::on() {
        return Err(format!(
            "This is playing on {screen}, which cannot be kept in step with a friend. Play it here first."
        ));
    }
    let db = state.db().ok_or("the library is still opening")?;
    let me = ProfileRepository::new(&db)
        .get(state.profile().await?)
        .await
        .map_err(err)?;
    if me.is_some_and(|p| p.is_kids) {
        return Err("A kids profile does not watch with others.".into());
    }
    Ok(db)
}

const RELAY: &str = "together.relay";
fn name_key(profile: i64) -> String {
    format!("together.name.{profile}")
}

/// Open a room, for the film playing or the next one. Its code is in the answer's `code`.
#[tauri::command]
#[specta::specta]
pub async fn together_open(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<(), String> {
    let db = may(&state).await?;
    let settings = ProfileRepository::new(&db);
    let profile = state.profile().await?;
    settings
        .set_setting(&name_key(profile), name.trim())
        .await
        .map_err(err)?;
    let relay = settings
        .setting(RELAY)
        .await
        .map_err(err)?
        .and_then(|r| relay(&r));
    let_go().await;
    let door = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
        .await
        .map_err(err)?;
    let port = door.local_addr().map_err(err)?.port();
    let near = sinephile_cast::addresses()
        .first()
        .map(|ip| SocketAddrV4::new(*ip, port));
    // A trial on somebody's own network leaves their router alone.
    let alone = cfg!(debug_assertions) && std::env::var_os("SINEPHILE_NO_ROUTER").is_some();
    let opened = match alone {
        true => Err(router::Shut::NoRouter),
        false => router::open(port).await,
    };
    let (opening, outside) = match opened {
        Ok(opening) => (Some(opening), None),
        Err(why) => (None, Some(why.to_string())),
    };
    let far = opening.as_ref().map(|o| o.outside);
    let invite = Invite {
        near,
        far,
        relay,
        ..Invite::new()
    };
    // Not the code: it is a key.
    tracing::info!(?invite, ?outside, "a room is open");
    let code = invite.written();
    let room = Arc::new(room::open(invite, door, &name, Arc::new(Here(app.clone()))));
    let film = OPEN.lock().expect("open").clone();
    if film.is_some() {
        room.film(film).await;
    }
    hold(
        &app,
        Held {
            turn: TURNS.fetch_add(1, Ordering::SeqCst),
            room,
            leading: true,
            code: Some(code),
            outside,
            door: opening,
        },
    );
    Ok(())
}

/// Go into a friend's room by its code.
#[tauri::command]
#[specta::specta]
pub async fn together_join(
    app: AppHandle,
    state: State<'_, AppState>,
    code: String,
    name: String,
) -> Result<(), String> {
    let invite = Invite::read(&code).map_err(err)?;
    let db = may(&state).await?;
    let profile = state.profile().await?;
    ProfileRepository::new(&db)
        .set_setting(&name_key(profile), name.trim())
        .await
        .map_err(err)?;
    let_go().await;
    let room = Arc::new(room::join(invite, &name, Arc::new(Here(app.clone()))));
    hold(
        &app,
        Held {
            turn: TURNS.fetch_add(1, Ordering::SeqCst),
            room,
            leading: false,
            code: None,
            outside: None,
            door: None,
        },
    );
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn together_say(text: String) -> Result<(), String> {
    let room = ROOM.lock().expect("room").as_ref().map(|r| r.room.clone());
    room.ok_or("You are not in a room.")?.say(&text).await;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn together_leave() -> Result<(), String> {
    let room = ROOM.lock().expect("room").as_ref().map(|r| r.room.clone());
    if let Some(room) = room {
        room.leave().await;
    }
    Ok(())
}

/// Leave the room there is, and wait until it is: another begins, or the app closes.
pub(crate) async fn let_go() {
    let held = ROOM.lock().expect("room").take();
    let Some(held) = held else { return };
    let mut view = held.room.view.clone();
    held.room.leave().await;
    let over = view.wait_for(|v| matches!(v.phase, Phase::Over(_)));
    let _ = tokio::time::timeout(Duration::from_secs(2), over).await;
    if let Some(door) = held.door {
        let _ = tokio::time::timeout(Duration::from_secs(2), door.close()).await;
    }
}

/// How a friend sees the person here, and the relay their rooms use, if any.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TogetherSettings {
    pub name: String,
    pub relay: String,
}

#[tauri::command]
#[specta::specta]
pub async fn together_settings(state: State<'_, AppState>) -> Result<TogetherSettings, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profiles = ProfileRepository::new(&db);
    let id = state.profile().await?;
    let name = match profiles.setting(&name_key(id)).await.map_err(err)? {
        Some(name) => name,
        // The one a person gave their profile; never the one it came with.
        None => profiles
            .get(id)
            .await
            .map_err(err)?
            .filter(|p| p.name != "You")
            .map_or(String::new(), |p| p.name),
    };
    let relay = profiles.setting(RELAY).await.map_err(err)?;
    Ok(TogetherSettings {
        name,
        relay: relay.unwrap_or_default(),
    })
}

/// The relay for the rooms opened from now on; an empty one is none.
#[tauri::command]
#[specta::specta]
pub async fn set_together_relay(state: State<'_, AppState>, address: String) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let kept = match address.trim() {
        "" => String::new(),
        given => {
            relay(given).ok_or("Write it as a name and a port, such as relay.example:4714.")?
        }
    };
    ProfileRepository::new(&db)
        .set_setting(RELAY, &kept)
        .await
        .map_err(err)
}
