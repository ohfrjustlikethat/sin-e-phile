//! Subtitles (SPEC.md Phase 10). **Thin**: the chain, alignment, quota and nudges are
//! `crates/subtitles`; this reads the settings, hands the crate what the player knows,
//! and applies its answer to the player.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::{
    CredentialRepository, EpisodeRepository, SegmentRepository, SeriesPlayback, SubtitleRepository,
};
use sinephile_persistence::Db;
use sinephile_player::SubtitleStyle;
use sinephile_subtitles::opensubtitles::{OpenSubtitles, FREE_DAILY};
use sinephile_subtitles::plan::{
    self, Alignment, Asked, Before, Ffmpeg, Film, Plan, Show, Stream, Track, Wants,
};

use crate::commands::player::PlayerRuntime;
use crate::state::AppState;
use crate::tiers::Capability;

const SETTINGS_KEY: &str = "subtitles.settings";
/// Ten minutes of audio is what alignment hears: enough for confidence (the corpus is
/// 8–12 minute films), little enough to extract in seconds.
const ALIGN_SECONDS: u32 = 600;

/// The viewer's subtitle settings, per profile.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SubtitleSettings {
    /// Languages, most preferred first (`en`, `fr`).
    pub languages: Vec<String>,
    /// Subtitles even when the audio is in one of `languages`.
    pub always: bool,
    pub font: String,
    pub size: u32,
    pub position: u32,
    pub background: bool,
    /// `#RRGGBB` (Phase 16); settings saved before it read as white.
    #[serde(default = "white")]
    pub colour: String,
    /// 0 … 6 (Phase 16); settings saved before it read as mpv's 3.
    #[serde(default = "three")]
    pub outline: u32,
    /// A second language shown with the first (Appendix F, I06).
    #[serde(default)]
    pub second: Option<String>,
}

fn white() -> String {
    "#FFFFFF".into()
}

fn three() -> u32 {
    3
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        let s = SubtitleStyle::default();
        Self {
            languages: vec!["en".into()],
            always: false,
            font: s.font,
            size: s.size,
            position: s.position,
            background: s.background,
            colour: s.colour,
            outline: s.outline,
            second: None,
        }
    }
}

impl SubtitleSettings {
    fn style(&self) -> SubtitleStyle {
        SubtitleStyle {
            font: self.font.clone(),
            size: self.size,
            position: self.position,
            background: self.background,
            colour: self.colour.clone(),
            outline: self.outline,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SubtitleSettingsView {
    pub settings: SubtitleSettings,
    /// Whether this profile has its own OpenSubtitles key.
    pub has_key: bool,
    /// Downloads spent today, and the daily budget.
    pub used_today: u32,
    pub budget: u32,
    /// What OpenSubtitles last said is left today, if it said.
    pub server_remaining: Option<u32>,
}

/// What is showing now, for the nudge: (file, subtitle, nudge in ms).
static CURRENT: Mutex<Option<(String, String, i64)>> = Mutex::new(None);

/// What plays, for the player's own subtitle controls (Phase 16) and for what a show is remembered by (Phase 24).
#[derive(Debug, Clone)]
struct Playing {
    /// The player's target: a path or a URL.
    target: String,
    /// What a stream's subtitles are remembered by, its address changing from one launch to the next.
    key: Option<String>,
    /// Who watches, and which show, when it is an episode. `None` too in a private session, which leaves no trace.
    show: Option<(i64, i64)>,
}
static PLAYING: Mutex<Option<Playing>> = Mutex::new(None);

/// The subtitle file showing with its language, to be aligned again.
static SHOWING: Mutex<Option<Showing>> = Mutex::new(None);
/// Which subtitle each track loaded from a file is, by the player's track id: what its nudge is kept by.
static LOADED: Mutex<Option<HashMap<i64, String>>> = Mutex::new(None);

/// The subtitle file showing: its path, language, and the name the player's list gives it.
type Showing = (std::path::PathBuf, Option<String>, String);

/// How long a subtitle file in a torrent may take to come, and a stream's two ends.
const FETCH_WAIT: Duration = Duration::from_secs(45);
const ENDS_WAIT: Duration = Duration::from_secs(20);

/// The name of a track the app chose by itself (the chain's pick). A file a person loads or
/// chooses is named for itself (round 10).
const CHOSEN_BY_THE_APP: &str = "sin-e-phile";
/// And for ones made here from the film's sound (`commands/made.rs`).
const MADE_HERE: &str = "Made on this PC";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn today() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    sinephile_subtitles::utc_day(now)
}

pub(crate) async fn settings(state: &AppState) -> Result<SubtitleSettings, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    let raw = CredentialRepository::new(&db)
        .get(profile, SETTINGS_KEY)
        .await
        .map_err(err)?;
    Ok(raw
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default())
}

#[tauri::command]
#[specta::specta]
pub async fn subtitle_settings(state: State<'_, AppState>) -> Result<SubtitleSettingsView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    let has_key = CredentialRepository::new(&db)
        .opensubtitles_key(profile)
        .await
        .map_err(err)?
        .is_some();
    let q = SubtitleRepository::new(&db)
        .quota("opensubtitles", &today())
        .await
        .map_err(err)?;
    Ok(SubtitleSettingsView {
        settings: settings(&state).await?,
        has_key,
        used_today: q.used.max(0) as u32,
        budget: FREE_DAILY as u32,
        server_remaining: q.server_remaining.map(|r| r.max(0) as u32),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn set_subtitle_settings(
    state: State<'_, AppState>,
    settings: SubtitleSettings,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    let json = serde_json::to_string(&settings).map_err(err)?;
    CredentialRepository::new(&db)
        .set(profile, SETTINGS_KEY, &json)
        .await
        .map_err(err)?;
    // The style shows at once if something is playing.
    if let Some(rt) = state.player() {
        rt.player
            .set_subtitle_style(&settings.style())
            .map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn set_opensubtitles_key(state: State<'_, AppState>, key: String) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    // Checked as it is entered (Phase 16). Refused: not saved. Unreachable: saved, since
    // being offline says nothing about the key.
    let http: Arc<dyn sinephile_metadata_api::Transport> = state.http.clone();
    match OpenSubtitles::new(http, key.trim().to_string())
        .check()
        .await
    {
        Err(sinephile_subtitles::fetch::FetchError::BadKey) => {
            return Err("OpenSubtitles did not accept that key. Check it on your OpenSubtitles account page.".into());
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not check the OpenSubtitles key; saved unchecked")
        }
        Ok(()) => {}
    }
    CredentialRepository::new(&db)
        .set_opensubtitles_key(profile, &key)
        .await
        .map_err(err)
}

#[tauri::command]
#[specta::specta]
pub async fn clear_opensubtitles_key(state: State<'_, AppState>) -> Result<bool, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    CredentialRepository::new(&db)
        .clear_opensubtitles_key(profile)
        .await
        .map_err(err)
}

/// Move the subtitles by `delta_ms` (G earlier, H later) and remember it for this file and
/// subtitle (Phase 10 E5). Returns the nudge now in force.
#[tauri::command]
#[specta::specta]
pub async fn subtitle_nudge(state: State<'_, AppState>, delta_ms: i32) -> Result<i32, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let (file, sub, total) = {
        let mut current = CURRENT.lock().expect("current");
        let Some((file, sub, nudge)) = current.as_mut() else {
            return Err("no subtitles are showing".into());
        };
        *nudge += i64::from(delta_ms);
        (file.clone(), sub.clone(), *nudge)
    };
    rt.player
        .set_subtitle_delay(total as f64 / 1000.0)
        .map_err(err)?;
    let db = state.db().ok_or("the library is still opening")?;
    SubtitleRepository::new(&db)
        .set_nudge(&file, &sub, total)
        .await
        .map_err(err)?;
    remember(&db, |show| show.subtitle_delay_ms = total).await;
    Ok(total as i32)
}

/// Appendix F, I05: how the show playing is watched, changed. A film, and a private session, leave nothing.
async fn remember(db: &Db, change: impl FnOnce(&mut SeriesPlayback)) {
    let show = PLAYING
        .lock()
        .expect("playing")
        .as_ref()
        .and_then(|p| p.show);
    let Some((profile, series)) = show else {
        return;
    };
    let repo = SegmentRepository::new(db);
    let kept = async {
        let mut show = repo.playback_of(profile, series).await?;
        change(&mut show);
        repo.set_playback(profile, series, &show).await
    };
    if let Err(error) = kept.await {
        tracing::warn!(%error, "how this show is watched could not be kept");
    }
}

/// How a show was last watched: who watches it and which it is, and what they chose.
pub(crate) struct Memory {
    show: Option<(i64, i64)>,
    playback: SeriesPlayback,
}

/// The memory of the show `item` is an episode of; an empty one for a film.
pub(crate) async fn memory(state: &AppState, item: Option<i64>) -> Memory {
    let known = async {
        let (db, item) = (state.db()?, item?);
        let series = EpisodeRepository::new(&db)
            .series_of_many(&[item])
            .await
            .ok()?;
        let series = series.first()?.1;
        let profile = state.profile().await.ok()?;
        let playback = SegmentRepository::new(&db)
            .playback_of(profile, series)
            .await
            .ok()?;
        let private = crate::commands::profiles::is_private(profile);
        Some(Memory {
            show: (!private).then_some((profile, series)),
            playback,
        })
    };
    known.await.unwrap_or(Memory {
        show: None,
        playback: SeriesPlayback::default(),
    })
}

impl Memory {
    /// The film is loaded and nothing has played yet: its sound in the track this show is watched with.
    pub(crate) fn choose_sound(&self, player: &sinephile_player::Player) {
        let (language, title) = (&self.playback.audio_language, &self.playback.audio_title);
        if language.is_none() && title.is_none() {
            return;
        }
        let sound = player.tracks().into_iter().filter(|t| t.kind == "audio");
        let tracks: Vec<sinephile_player::Track> = sound.collect();
        // No sound at all is another app's holding the device (I20), not a choice.
        let Some(now) = tracks.iter().find(|t| t.selected) else {
            return;
        };
        let offered: Vec<Track> = tracks.iter().map(track).collect();
        match plan::same_track(&offered, language.as_deref(), title.as_deref()) {
            Some(t) if t.id != now.id => {
                if let Err(error) = player.set_audio(t.id) {
                    tracing::warn!(%error, "this show's sound track");
                }
            }
            _ => {}
        }
    }

    fn subtitles(&self) -> Before {
        let p = &self.playback;
        Before {
            off: p.subtitle_language.as_deref() == Some(""),
            language: p.subtitle_language.clone().filter(|l| !l.is_empty()),
            title: p.subtitle_title.clone(),
            delay_ms: p.subtitle_delay_ms,
        }
    }
}

fn track(t: &sinephile_player::Track) -> Track {
    Track {
        id: t.id,
        language: t.lang.clone(),
        title: t.title.clone(),
        forced: t.forced,
    }
}

/// The viewer chose a sound track: this show's from now on.
pub(crate) async fn chose_sound(state: &AppState, id: i64) {
    let (Some(rt), Some(db)) = (state.player(), state.db()) else {
        return;
    };
    let tracks = rt.player.tracks();
    let Some(t) = tracks.iter().find(|t| t.kind == "audio" && t.id == id) else {
        return;
    };
    remember(&db, |show| {
        show.audio_language = t.lang.clone();
        show.audio_title = t.title.clone();
    })
    .await;
}

/// The viewer chose a subtitle track, or none: this show's from now on, moved as they once moved it for this film.
pub(crate) async fn chose_subtitles(state: &AppState, id: Option<i64>) -> Result<(), String> {
    let (Some(rt), Some(db)) = (state.player(), state.db()) else {
        return Ok(());
    };
    let Some(id) = id else {
        *CURRENT.lock().expect("current") = None;
        remember(&db, |show| {
            show.subtitle_language = Some(String::new());
            show.subtitle_title = None;
        })
        .await;
        return Ok(());
    };
    let tracks = rt.player.tracks();
    let Some(t) = tracks.iter().find(|t| t.kind == "sub" && t.id == id) else {
        return Ok(());
    };
    let loaded = LOADED
        .lock()
        .expect("loaded")
        .as_ref()
        .and_then(|l| l.get(&id).cloned());
    let sub =
        loaded.unwrap_or_else(|| sinephile_subtitles::Origin::Embedded { track_id: id }.key());
    now_showing(&rt, &db, sub).await?;
    let (language, title) = (t.lang.clone(), t.title.clone().filter(|_| !t.external));
    remember(&db, |show| {
        // A track that says no language cannot be found again in the next episode.
        if language.is_some() {
            show.subtitle_language = language;
            show.subtitle_title = title;
        }
    })
    .await;
    Ok(())
}

/// Subtitle `sub` of what plays is the one showing, by the viewer's own hand: moved as they last moved it, and no
/// longer one passed over.
async fn now_showing(rt: &PlayerRuntime, db: &Db, sub: String) -> Result<(), String> {
    let Some(target) = playing() else {
        return Ok(());
    };
    let file = tauri::async_runtime::spawn_blocking(move || file_key(&target))
        .await
        .map_err(err)?;
    let repo = SubtitleRepository::new(db);
    repo.accept(&file, Some(&sub)).await.map_err(err)?;
    let nudge = repo.nudge(&file, &sub).await.map_err(err)?.unwrap_or(0);
    rt.player
        .set_subtitle_delay(nudge as f64 / 1000.0)
        .map_err(err)?;
    *CURRENT.lock().expect("current") = Some((file, sub, nudge));
    Ok(())
}

/// The subtitle track just loaded and showing is `sub`.
fn loaded_as(rt: &PlayerRuntime, sub: &str) {
    let tracks = rt.player.tracks();
    if let Some(t) = tracks.iter().find(|t| t.kind == "sub" && t.selected) {
        LOADED
            .lock()
            .expect("loaded")
            .get_or_insert_with(Default::default)
            .insert(t.id, sub.into());
    }
}

/// A film that streams, for what only the stream can say (`plan::Stream`; Appendix F, I53).
struct Streamed {
    target: String,
    /// The torrent's id and the film's file in it, when it is one.
    torrent: Option<(Arc<sinephile_torrent::Engine>, String, usize)>,
}

impl Stream for Streamed {
    fn hash(&self) -> Asked<'_, String> {
        Box::pin(async {
            let (size, head, tail) =
                sinephile_downloads::direct::ends(&self.target, ENDS_WAIT).await?;
            Some(sinephile_subtitles::hash::movie_hash(size, &head, &tail))
        })
    }
    fn fetch(&self, index: u32) -> Asked<'_, PathBuf> {
        Box::pin(async move {
            let (engine, id, film) = self.torrent.as_ref()?;
            sinephile_torrent::play::beside(engine, id, *film, index as usize, FETCH_WAIT)
                .await
                .inspect_err(|error| tracing::warn!(%error, "subtitles in the torrent"))
                .ok()
        })
    }
}

/// Once the first frame is up: decide the subtitle, align it if it needs it, and show it. `current` says
/// whether this film is still the one playing when the answer is ready.
pub(crate) async fn open_for(
    state: &AppState,
    rt: Arc<PlayerRuntime>,
    target: String,
    memory: &Memory,
    current: impl Fn() -> bool + Send + 'static,
) -> Result<(), String> {
    *CURRENT.lock().expect("current") = None;
    *SHOWING.lock().expect("showing") = None;
    *LOADED.lock().expect("loaded") = None;
    let route = state
        .torrent_if_started()
        .and_then(|t| t.server.route_of(&target));
    *PLAYING.lock().expect("playing") = Some(Playing {
        target,
        key: route.map(|r| sinephile_binge::torrent_source(&r)),
        show: memory.show,
    });
    let wanted = settings(state).await?;
    rt.player.set_subtitle_style(&wanted.style()).map_err(err)?;
    rt.player.set_second_subtitles(None).map_err(err)?;
    let wants = Wants {
        languages: wanted.languages.clone(),
        always: wanted.always,
        second: wanted.second.clone(),
        before: memory.subtitles(),
    };
    let decided = decide(state, rt.clone(), wants).await?;
    if current() {
        show(&rt, &decided)?;
    }
    Ok(())
}

/// What `wants` comes to for the film playing. On a blocking thread: extracting audio and aligning take seconds.
async fn decide(state: &AppState, rt: Arc<PlayerRuntime>, wants: Wants) -> Result<Plan, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let playing = PLAYING.lock().expect("playing").clone();
    let Playing { target, key, .. } = playing.ok_or("nothing is playing")?;
    let profile = state.profile().await?;
    let account = CredentialRepository::new(&db)
        .opensubtitles_key(profile)
        .await
        .map_err(err)?;
    let http: Arc<dyn sinephile_metadata_api::Transport> = state.http.clone();
    let provider = account.map(|k| OpenSubtitles::new(http, k));
    let vad = state
        .effective_tier()
        .allows(Capability::VadSubtitleAlignment);
    let data = crate::logging::data_dir();
    // The torrent it streams from, with its files.
    let swarm = state.torrent_if_started().and_then(|t| {
        let route = t.server.route_of(&target)?;
        let (id, file) = sinephile_torrent::play::streamed(&t.engine, &route)?;
        let files = t.engine.files(&id).ok()?;
        Some((t.engine.clone(), id, file, files))
    });
    tauri::async_runtime::spawn_blocking(move || {
        let tracks = rt.player.tracks();
        let audio = tracks
            .iter()
            .find(|t| t.kind == "audio" && t.selected)
            .and_then(|t| t.lang.clone());
        let local = std::path::Path::new(&target);
        let local = local.is_file().then_some(local);
        let files = swarm.iter().flat_map(|(_, _, _, files)| files);
        let torrent = files.map(|f| (f.index as u32, f.path.clone())).collect();
        let file_index = swarm.as_ref().map_or(0, |(_, _, file, _)| *file as u32);
        let stream = Streamed {
            target: target.clone(),
            torrent: swarm.map(|(engine, id, file, _)| (engine, id, file)),
        };
        let film = Film {
            target: &target,
            local,
            key,
            audio_language: audio.as_deref(),
            tracks: tracks
                .iter()
                // Only tracks inside the file: an external one is a file the chain
                // already considers (and aligns).
                .filter(|t| t.kind == "sub" && !t.external)
                .map(track)
                .collect(),
            torrent,
            file_index,
            stream: local.is_none().then_some(&stream as &dyn Stream),
        };
        let speech = Ffmpeg {
            target: &target,
            seconds: ALIGN_SECONDS,
        };
        // A stream's subtitles are its own torrent's or found by its bytes, both timed for it: ten minutes of it are
        // not fetched ahead of the picture to check.
        let alignment = if vad && local.is_some() {
            Alignment::Speech(&speech)
        } else {
            Alignment::Duration(rt.player.state().duration.map(|d| (d * 1000.0) as i64))
        };
        tauri::async_runtime::block_on(plan::plan(
            &db,
            &data,
            provider.as_ref(),
            &film,
            &wants,
            alignment,
            &today(),
        ))
        .map_err(err)
    })
    .await
    .map_err(err)?
}

/// What was decided, given to the player.
fn show(rt: &PlayerRuntime, decided: &Plan) -> Result<(), String> {
    let p = &rt.player;
    let title = if decided.subtitle_key.as_deref() == Some("made") {
        MADE_HERE
    } else {
        CHOSEN_BY_THE_APP
    };
    match &decided.show {
        Show::Off { why } => {
            tracing::info!(%why, "subtitles off");
            p.set_subtitles(None).map_err(err)?;
        }
        Show::Embedded { track_id } => {
            tracing::info!(track_id, "subtitles: the embedded track");
            p.set_subtitles(Some(*track_id)).map_err(err)?;
        }
        Show::File {
            path,
            language,
            note,
            ..
        } => {
            tracing::info!(path = %path.display(), %note, "subtitles: a file");
            p.add_subtitle(&path.to_string_lossy(), title, language.as_deref())
                .map_err(err)?;
            *SHOWING.lock().expect("showing") =
                Some((path.clone(), language.clone(), title.into()));
            if let Some(sub) = &decided.subtitle_key {
                loaded_as(rt, sub);
            }
        }
    }
    if let Some(sub) = decided.subtitle_key.clone() {
        p.set_subtitle_delay(decided.nudge_ms as f64 / 1000.0)
            .map_err(err)?;
        *CURRENT.lock().expect("current") = Some((decided.file_key.clone(), sub, decided.nudge_ms));
    }
    match &decided.second {
        Some(Show::Embedded { track_id }) => p.set_second_subtitles(Some(*track_id)),
        Some(Show::File { path, language, .. }) => {
            p.add_second_subtitle(&path.to_string_lossy(), title, language.as_deref())
        }
        Some(Show::Off { .. }) | None => Ok(()),
    }
    .map_err(err)
}

/// Appendix F, I11: "Try the next subtitle". The one showing is wrong for this film: it is passed over, and the next
/// best shown in its place, now and whenever this film is opened. Says which it is, or that there is no other.
#[tauri::command]
#[specta::specta]
pub async fn subtitle_next(state: State<'_, AppState>) -> Result<String, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let db = state.db().ok_or("the library is still opening")?;
    let repo = SubtitleRepository::new(&db);
    let wrong = CURRENT.lock().expect("current").clone();
    if let Some((file, sub, _)) = &wrong {
        repo.reject(file, sub).await.map_err(err)?;
    }
    let wanted = settings(&state).await?;
    let wants = Wants {
        languages: wanted.languages.clone(),
        always: true,
        ..Wants::default()
    };
    let decided = decide(&state, rt.clone(), wants).await?;
    if matches!(decided.show, Show::Off { .. }) {
        // Every one gone through: the next press starts the round again.
        repo.accept(&decided.file_key, None).await.map_err(err)?;
        return Ok("No other subtitles for this one".into());
    }
    show(&rt, &decided)?;
    let (language, title) = (decided.language.clone(), decided.title.clone());
    remember(&db, |show| {
        show.subtitle_language = language;
        show.subtitle_title = title;
    })
    .await;
    let named = decided.title.or_else(|| {
        let key = decided.subtitle_key?;
        let (kind, name) = key.split_once(':').unwrap_or((key.as_str(), ""));
        Some(match kind {
            "file" | "torrent" => name.rsplit('/').next().unwrap_or(name).to_string(),
            "made" => MADE_HERE.into(),
            "embedded" => "The next track".into(),
            _ => "Another from OpenSubtitles".into(),
        })
    });
    Ok(named.unwrap_or_else(|| "The next subtitles".into()))
}

// ---- the player's own subtitle controls (Phase 16) -------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SubtitleOfferView {
    pub file_id: String,
    pub language: String,
    pub hash_match: bool,
    pub downloads: i32,
    pub release: Option<String>,
}

/// What is playing: a path or a URL.
pub(crate) fn playing() -> Option<String> {
    PLAYING.lock().ok()?.as_ref().map(|p| p.target.clone())
}

/// What a film's subtitles are remembered by: its file's hash, a stream's torrent and file, else its address.
pub(crate) fn file_key(target: &str) -> String {
    let streamed = PLAYING.lock().ok().and_then(|p| {
        p.as_ref()
            .filter(|p| p.target == target)
            .and_then(|p| p.key.clone())
    });
    if let Some(key) = streamed {
        return key;
    }
    let local = std::path::Path::new(target);
    local
        .is_file()
        .then(|| sinephile_subtitles::hash::of_file(local).ok().flatten())
        .flatten()
        .unwrap_or_else(|| target.to_string())
}

/// Show the subtitles being made for `target`, if it is still what plays: a new track the first time, and from then
/// on read again, without showing it again if the viewer has since chosen another.
pub(crate) fn show_made(state: &AppState, target: &str, path: &std::path::Path, language: &str) {
    if playing().as_deref() != Some(target) {
        return;
    }
    let Some(rt) = state.player() else { return };
    let subs = || rt.player.tracks().into_iter().filter(|t| t.kind == "sub");
    let made = subs().find(|t| t.title.as_deref() == Some(MADE_HERE));
    let file = path.to_string_lossy();
    let shown = match made {
        None => rt
            .player
            .add_subtitle(&file, MADE_HERE, Some(language))
            .inspect(|()| loaded_as(&rt, "made")),
        Some(t) => rt
            .player
            .renew_subtitle(&t, &file, MADE_HERE, Some(language)),
    };
    if let Err(e) = shown {
        tracing::warn!("the made subtitles could not be shown: {e}");
    }
}

/// The playing film's hash, the key OpenSubtitles matches on: of its file, or of a stream's two ends (Appendix F, I53).
async fn playing_hash() -> Result<String, String> {
    let target = playing().ok_or("nothing is playing")?;
    let file = std::path::PathBuf::from(&target);
    if !file.is_file() {
        let stream = Streamed {
            target,
            torrent: None,
        };
        return stream.hash().await.ok_or_else(|| {
            "This stream does not give enough of itself to match subtitles to.".into()
        });
    }
    tauri::async_runtime::spawn_blocking(move || sinephile_subtitles::hash::of_file(&file))
        .await
        .map_err(err)?
        .map_err(err)?
        .ok_or_else(|| "this file is too small to match subtitles to".to_string())
}

/// The profile's OpenSubtitles client, or why there is none.
async fn provider(state: &AppState) -> Result<OpenSubtitles, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    let key = CredentialRepository::new(&db)
        .opensubtitles_key(profile)
        .await
        .map_err(err)?
        .ok_or("Add your OpenSubtitles key in Settings, Subtitles, to search for subtitles.")?;
    let http: Arc<dyn sinephile_metadata_api::Transport> = state.http.clone();
    Ok(OpenSubtitles::new(http, key))
}

/// Align `path` to the playing film where the tier allows, load it and show it. Returns
/// what alignment did, in words.
async fn show_file(
    state: &AppState,
    path: std::path::PathBuf,
    language: Option<String>,
    title: String,
    sub: String,
) -> Result<String, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let db = state.db().ok_or("the library is still opening")?;
    let target = playing().ok_or("nothing is playing")?;
    let vad = state
        .effective_tier()
        .allows(Capability::VadSubtitleAlignment);
    let data = crate::logging::data_dir();
    let (playing_now, language_shown, name) = (rt.clone(), language.clone(), sub.clone());
    let note = tauri::async_runtime::spawn_blocking(move || {
        let on_disk = std::path::Path::new(&target).is_file();
        let file_key = file_key(&target);
        let speech = Ffmpeg {
            target: &target,
            seconds: ALIGN_SECONDS,
        };
        let alignment = if vad && on_disk {
            Alignment::Speech(&speech)
        } else {
            Alignment::Duration(rt.player.state().duration.map(|d| (d * 1000.0) as i64))
        };
        let shown = plan::prepare(&data, &path, language, &file_key, alignment);
        let Show::File {
            path,
            language,
            note,
            ..
        } = shown
        else {
            return Err("that subtitle could not be prepared".to_string());
        };
        rt.player
            .add_subtitle(&path.to_string_lossy(), &title, language.as_deref())
            .map_err(err)?;
        loaded_as(&rt, &name);
        *SHOWING.lock().expect("showing") = Some((path, language, title));
        Ok(note)
    })
    .await
    .map_err(err)??;
    now_showing(&playing_now, &db, sub).await?;
    remember(&db, |show| {
        if language_shown.is_some() {
            show.subtitle_language = language_shown;
            show.subtitle_title = None;
        }
    })
    .await;
    Ok(note)
}

/// What OpenSubtitles has for the playing film, best first. Searching spends nothing.
#[tauri::command]
#[specta::specta]
pub async fn subtitle_offers(state: State<'_, AppState>) -> Result<Vec<SubtitleOfferView>, String> {
    let hash = playing_hash().await?;
    let os = provider(&state).await?;
    let languages = settings(&state).await?.languages;
    Ok(sinephile_subtitles::fetch::offers(&os, &hash, &languages)
        .await
        .map_err(err)?
        .into_iter()
        .map(|o| SubtitleOfferView {
            file_id: o.file_id,
            language: o.language,
            hash_match: o.hash_match,
            downloads: o.downloads.min(i64::from(i32::MAX)) as i32,
            release: o.release,
        })
        .collect())
}

/// Download the offer the viewer chose (within today's budget), align it and show it.
#[tauri::command]
#[specta::specta]
pub async fn subtitle_choose(
    state: State<'_, AppState>,
    offer: SubtitleOfferView,
) -> Result<String, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let hash = playing_hash().await?;
    let os = provider(&state).await?;
    // Listed in the player by the release the person chose.
    let title = offer
        .release
        .clone()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| "OpenSubtitles".into());
    let chosen = sinephile_subtitles::fetch::Offer {
        file_id: offer.file_id,
        language: offer.language,
        hash_match: offer.hash_match,
        downloads: i64::from(offer.downloads),
        release: offer.release,
    };
    let data = crate::logging::data_dir();
    let found = sinephile_subtitles::fetch::take(&db, &os, &data, &hash, &chosen, &today())
        .await
        .map_err(err)?
        .ok_or("Today's subtitle downloads are used up; they reset at midnight UTC.")?;
    let sinephile_subtitles::Origin::Downloaded { relative_path, .. } = &found.origin else {
        return Err("that subtitle could not be saved".into());
    };
    show_file(
        &state,
        data.join(relative_path),
        found.language.clone(),
        title,
        found.origin.key(),
    )
    .await
}

/// A subtitle file from disk, chosen in Windows' file picker, aligned and shown.
#[tauri::command]
#[specta::specta]
pub async fn subtitle_load(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    use tauri::Manager as _;
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        std::thread::spawn(move || {
            let pattern = sinephile_subtitles::files::picker_pattern();
            crate::commands::library::picker::file(
                owner,
                "Load subtitles",
                Some(("Subtitles", &pattern)),
            )
        })
        .join()
        .unwrap_or(None)
    })
    .await
    .map_err(err)?;
    let Some(path) = picked else {
        return Ok(None);
    };
    let path = std::path::PathBuf::from(path);
    let title = sinephile_subtitles::files::track_title(&path);
    let sub = sinephile_subtitles::Origin::Sidecar {
        path: path.to_string_lossy().into_owned(),
    };
    show_file(&state, path, None, title, sub.key())
        .await
        .map(Some)
}

/// Align the showing subtitle file again, from its original.
#[tauri::command]
#[specta::specta]
pub async fn subtitle_realign(state: State<'_, AppState>) -> Result<String, String> {
    let (path, language, title) = SHOWING
        .lock()
        .expect("showing")
        .clone()
        .ok_or("Only a subtitle file can be aligned again; this one is part of the film.")?;
    let sub = CURRENT.lock().expect("current").clone();
    let sub = sub.map_or_else(|| "file".to_string(), |(_, sub, _)| sub);
    show_file(&state, path, language, title, sub).await
}
