//! The detail page and Play (SPEC.md Phase 8). **Thin**: what plays and from where is
//! `crates/playback`; this gathers the pieces it needs and converts types.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::profiles::PlaybackPosition;
use sinephile_persistence::repositories::{MediaRepository, ProfileRepository};
use sinephile_sources::backends::all;
use sinephile_sources::overview;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct CreditView {
    /// For a link to their page (Phase 19, I46).
    pub person_id: i32,
    pub name: String,
    pub role: String,
    pub character: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ItemDetail {
    #[specta(type = i32)]
    pub id: i64,
    pub title: String,
    #[specta(type = Option<i32>)]
    pub year: Option<i64>,
    pub kind: String,
    #[specta(type = Option<i32>)]
    pub runtime_minutes: Option<i64>,
    pub synopsis: Option<String>,
    pub credits: Vec<CreditView>,
    /// IMDb's rating out of ten, and its votes: the facts column (Phase 19, I73).
    pub rating: Option<f64>,
    pub votes: Option<i32>,
    pub genres: Vec<String>,
    /// As Wikidata names them; empty until asked (ADR-0055).
    pub countries: Vec<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn item_detail(
    state: State<'_, AppState>,
    id: i32,
) -> Result<Option<ItemDetail>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let media = MediaRepository::new(&db);
    if !allowed(&state, &db, i64::from(id)).await? {
        return Ok(None);
    }
    // A detail page opened (Phase 15). A failure here costs a signal, never the page.
    if let Ok(me) = state.profile().await {
        // A private session notices nothing (I59).
        if !crate::commands::profiles::is_private(me) {
            let _ = ProfileRepository::new(&db)
                .record_signal(me, i64::from(id), "detail")
                .await;
        }
    }
    let Some(item) = media
        .by_id(i64::from(id))
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let credits = media
        .credits(item.id, 14)
        .await
        .map_err(|e| e.to_string())?;
    let facts = media
        .facts(&[item.id])
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .unwrap_or_default();
    Ok(Some(ItemDetail {
        id: item.id,
        title: item.primary_title,
        year: item.release_year,
        kind: item.kind.as_str().to_string(),
        runtime_minutes: item.runtime_minutes,
        synopsis: item.synopsis,
        credits: credits
            .into_iter()
            .map(|c| CreditView {
                person_id: c.person_id as i32,
                name: c.name,
                role: c.role,
                character: c.character,
            })
            .collect(),
        rating: facts.rating.map(|r| r as f64 / 10.0),
        votes: facts.votes.map(|v| v.min(i64::from(i32::MAX)) as i32),
        genres: facts.genres,
        countries: facts.countries,
    }))
}

/// Whether the profile watching may open `id`: anything, unless it is a kids profile.
async fn allowed(
    state: &AppState,
    db: &sinephile_persistence::Db,
    id: i64,
) -> Result<bool, String> {
    if !crate::commands::profiles::kids(state).await {
        return Ok(true);
    }
    Ok(MediaRepository::new(db)
        .suitable_for_children(&[id])
        .await
        .map_err(|e| e.to_string())?
        .contains(&id))
}

/// What Play will open, decided now (see `sinephile_playback::plan`).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PlayPlanView {
    pub title: String,
    pub open: String,
    pub start: Option<f64>,
    /// The source's display name.
    pub from: String,
    pub offered: u32,
    /// Audio languages some honest copy carries, primary subtags, most common first.
    pub languages: Vec<String>,
    /// The film's own language, if known: an original soundtrack versus a dub.
    pub original_language: Option<String>,
    /// Qualities on offer, best first, as wire names (`"full_hd"`).
    pub qualities: Vec<String>,
    /// When the chosen language or quality is not to be had, why, in words.
    pub unmet: Option<String>,
    /// "Why this source", one line under Play.
    pub why: String,
    /// Every candidate, best first, with its score term by term: the expert panel.
    pub candidates: Vec<CandidateView>,
}

/// One candidate as the expert panel shows it (SPEC.md Phase 9 E5).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct CandidateView {
    pub title: String,
    /// The source's display name.
    pub from: String,
    pub transport: String,
    /// `1080p`, or `unknown quality`.
    pub quality: String,
    /// `h264`, or `unknown`.
    pub codec: String,
    pub total: f64,
    pub sunk: Option<String>,
    pub unmet: Option<String>,
    pub local: bool,
    /// The one that opens.
    pub chosen: bool,
    pub terms: Vec<TermView>,
    /// Its place in the ranking: what `play_candidate` and `download_title` are given.
    pub index: u32,
    /// High dynamic range, when the source says so.
    pub hdr: bool,
    #[specta(type = Option<f64>)]
    pub size_bytes: Option<u64>,
    /// A swarm's seeders, when it is a swarm and they were counted.
    pub seeders: Option<u32>,
    /// Served directly (a web address or this PC): no swarm to count.
    pub direct: bool,
    /// Audio and subtitle languages it states, BCP 47.
    pub audio: Vec<String>,
    pub subtitles: Vec<String>,
    /// Why it would not start smoothly, if it would not (the author's "best stream").
    pub weak: Option<String>,
    /// It can be downloaded: a torrent or a web address, not a file already here.
    pub downloadable: bool,
}

/// A score term exactly as `sinephile_selection::Term` holds it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TermView {
    pub name: String,
    pub value: f64,
    pub weight: f64,
    pub why: String,
}

/// What the last plan would fall back to, for `player_open` (SPEC.md Phase 9, 9.4). Kept
/// here rather than sent through the page: the page only ever needs the address.
pub(crate) struct Planned {
    pub open: String,
    pub backend: String,
    pub fallbacks: Vec<source_protocol::SourceCandidate>,
    /// Every candidate in ranked order, and which are sunk: what the streams panel's rows
    /// play and download by index (Phase 16).
    pub ranked: Vec<(source_protocol::SourceCandidate, bool)>,
    /// For the download advisor and Download (Phase 13): which title, what the chosen
    /// copy resolved to, its size, whether it is already on this PC, and the runtime.
    pub media_item_id: i64,
    pub title: String,
    pub stream: Option<source_protocol::PlayableStream>,
    pub size_bytes: Option<u64>,
    pub local: bool,
    pub runtime_seconds: Option<f64>,
}

pub(crate) static PLANNED: Mutex<Option<Planned>> = Mutex::new(None);

/// The next episode's plan, made while this one's credits play (Phase 24): kept apart, because the one playing still
/// has its own streams to show and to fall back on.
static NEXT: Mutex<Option<Planned>> = Mutex::new(None);

/// The player closed without going on to the episode made ready: its swarm is paused, so nothing is fetched that nobody
/// watches. What came stays in the stream cache.
pub(crate) async fn drop_next(state: &AppState) {
    let next = NEXT.lock().expect("next").take();
    if let (Some(next), Some(rt)) = (next, state.torrent_if_started()) {
        sinephile_torrent::play::abandon(&rt.engine, &rt.server, &next.open).await;
    }
}

/// What was planned for `target`, for the player opening it.
pub(crate) fn planned_for(target: &str) -> Option<Planned> {
    let is = |p: &mut Planned| p.open == target;
    let next = NEXT.lock().expect("next").take_if(is);
    if next.is_some() {
        return next;
    }
    PLANNED.lock().expect("planned").take_if(is)
}

/// The sources as configured now: the same resolver the plan used.
pub(crate) async fn resolver(
    state: &AppState,
) -> Result<
    (
        sinephile_sources::Resolver,
        sinephile_sources::backends::Context,
    ),
    String,
> {
    let db = state.db().ok_or("the library is still opening")?;
    let (ctx, _) = overview::context_from(&db, state.http.clone(), state.untrusted_http.clone())
        .await
        .map_err(|e| e.to_string())?;
    let resolver = sinephile_sources::registry::resolver_from(&db, all(&ctx))
        .await
        .map_err(|e| e.to_string())?;
    Ok((resolver, ctx))
}

#[tauri::command]
#[specta::specta]
pub async fn prepare_play(
    state: State<'_, AppState>,
    id: i32,
    language: Option<String>,
    quality: Option<String>,
    preferred: Option<String>,
) -> Result<PlayPlanView, String> {
    let (planned, view) = plan(&state, id, language, quality, preferred).await?;
    *PLANNED.lock().expect("planned") = Some(planned);
    Ok(view)
}

/// Phase 24: the same for the next episode, while this one ends. A torrent starts here, so its first minutes are on
/// this PC by the time they are wanted.
#[tauri::command]
#[specta::specta]
pub async fn prepare_next(
    state: State<'_, AppState>,
    id: i32,
    language: Option<String>,
    quality: Option<String>,
    preferred: Option<String>,
) -> Result<PlayPlanView, String> {
    let (planned, view) = plan(&state, id, language, quality, preferred).await?;
    *NEXT.lock().expect("next") = Some(planned);
    Ok(view)
}

/// What this machine plays well and what the viewer asked for: the rules a copy is chosen by, whether it is played or
/// downloaded.
pub(crate) fn choice(
    state: &AppState,
    language: Option<String>,
    quality: Option<String>,
    preferred: Option<String>,
) -> sinephile_playback::Context {
    let tier = state.effective_tier();
    let hardware = state.hardware_profile();
    let resolution = |code: Option<String>| {
        code.as_deref()
            .and_then(sinephile_selection::resolution_from_code)
    };
    sinephile_playback::Context {
        machine: sinephile_playback::machine(
            tier.allows(crate::tiers::Capability::HighResPlayback),
            hardware.hardware_decode,
            sinephile_tiers::decoders(),
            hardware.hdr_display,
        ),
        audio_language: language,
        wanted: resolution(quality),
        // Settings → Playback (Phase 16): the healthy copy nearest it wins.
        preferred: resolution(preferred),
        ..Default::default()
    }
}

async fn plan(
    state: &AppState,
    id: i32,
    language: Option<String>,
    quality: Option<String>,
    preferred: Option<String>,
) -> Result<(Planned, PlayPlanView), String> {
    let db = state.db().ok_or("the library is still opening")?;
    if !allowed(state, &db, i64::from(id)).await? {
        return Err("This isn't available on a kids profile.".into());
    }
    let (resolver, ctx) = resolver(state).await?;
    // The engine starts here if a swarm might be needed; a failure to start it only
    // means swarms are skipped, not that nothing can play.
    let rt = state.torrent().await.ok();
    let torrent = rt.as_ref().map(|r| (&r.engine, &r.server));
    let choice = choice(state, language, quality, preferred);
    let profile = state.profile().await?;
    let plan = sinephile_playback::plan_as(
        &db,
        &resolver,
        torrent,
        i64::from(id),
        choice,
        Some(profile),
    )
    .await
    .map_err(|e| e.to_string())?;
    let chosen = plan.ranked.get(plan.chosen);
    let planned = Planned {
        open: plan.open.clone(),
        backend: plan.backend.clone(),
        fallbacks: plan.fallbacks(),
        ranked: plan
            .ranked
            .iter()
            .map(|(c, s)| (c.clone(), s.sunk.is_some()))
            .collect(),
        media_item_id: plan.media_item_id,
        title: plan.title.clone(),
        stream: plan.stream.clone(),
        size_bytes: chosen.and_then(|(c, _)| c.size_bytes),
        local: chosen.is_some_and(|(_, s)| s.local),
        runtime_seconds: plan
            .runtime_minutes
            .map(|m| f64::from(m) * 60.0)
            .or_else(|| chosen.and_then(|(c, _)| c.duration_seconds.map(f64::from))),
    };
    let view = PlayPlanView {
        from: overview::display_name(&plan.backend, &ctx.addons),
        title: plan.title,
        open: plan.open,
        start: plan.start,
        offered: plan.offered as u32,
        languages: plan.offers.languages,
        original_language: plan.original_language,
        qualities: plan
            .offers
            .qualities
            .into_iter()
            .map(|r| sinephile_selection::resolution_code(r).to_string())
            .collect(),
        why: plan
            .ranked
            .get(plan.chosen)
            .map(|(c, s)| sinephile_selection::why(c, s))
            .unwrap_or_default(),
        candidates: plan
            .ranked
            .iter()
            .enumerate()
            .map(|(i, (c, s))| CandidateView {
                title: c.title.clone(),
                from: overview::display_name(&c.provenance.backend, &ctx.addons),
                transport: format!("{:?}", c.transport).to_lowercase(),
                quality: sinephile_selection::resolution_label(c.quality.resolution).into(),
                codec: format!("{:?}", c.codec).to_lowercase(),
                total: s.total,
                sunk: s.sunk.clone(),
                unmet: s.unmet.clone(),
                local: s.local,
                chosen: i == plan.chosen,
                index: i as u32,
                hdr: c.quality.hdr,
                size_bytes: c.size_bytes,
                seeders: match c.health {
                    source_protocol::Health::Swarm { seeders, .. } => Some(seeders),
                    _ => None,
                },
                direct: matches!(c.health, source_protocol::Health::Direct),
                audio: c.languages.clone(),
                subtitles: c.subtitles.clone(),
                weak: s.weak.clone(),
                downloadable: c.transport != source_protocol::Transport::Local,
                terms: s
                    .terms
                    .iter()
                    .map(|t| TermView {
                        name: t.name.into(),
                        value: t.value,
                        weight: t.weight,
                        why: t.why.clone(),
                    })
                    .collect(),
            })
            .collect(),
        unmet: plan.score.unmet,
    };
    Ok((planned, view))
}

/// Play one candidate from the streams panel (Phase 16): it is resolved (a torrent starts
/// streaming) and becomes what the plan chose, so the player's fallbacks are the honest
/// copies ranked below it. Returns the address the player opens.
#[tauri::command]
#[specta::specta]
pub async fn play_candidate(
    state: State<'_, AppState>,
    id: i32,
    index: u32,
) -> Result<String, String> {
    let candidate = {
        let held = PLANNED.lock().expect("planned");
        let p = held
            .as_ref()
            .filter(|p| p.media_item_id == i64::from(id))
            .ok_or("open the title's page again")?;
        p.ranked
            .get(index as usize)
            .map(|(c, _)| c.clone())
            .ok_or("that stream is no longer listed")?
    };
    let (resolver, ctx) = resolver(&state).await?;
    let rt = state.torrent().await.ok();
    let torrent = rt.as_ref().map(|r| (&r.engine, &r.server));
    let (open, stream) = sinephile_playback::resolved(&resolver, torrent, &candidate).await?;
    let mut held = PLANNED.lock().expect("planned");
    if let Some(p) = held.as_mut().filter(|p| p.media_item_id == i64::from(id)) {
        p.open = open.clone();
        p.backend = overview::display_name(&candidate.provenance.backend, &ctx.addons);
        p.stream = Some(stream);
        p.size_bytes = candidate.size_bytes;
        p.local = candidate.transport == source_protocol::Transport::Local;
        p.fallbacks = p
            .ranked
            .iter()
            .skip(index as usize + 1)
            .filter(|(_, sunk)| !sunk)
            .map(|(c, _)| c.clone())
            .collect();
    }
    Ok(open)
}

/// What one candidate of the last plan for `id` resolves to, for a download of exactly that
/// stream (the streams panel's download icon, Phase 16). Nothing starts streaming.
pub(crate) async fn candidate_stream(
    state: &AppState,
    id: i64,
    index: u32,
) -> Result<(source_protocol::PlayableStream, Option<u64>), String> {
    let candidate = {
        let held = PLANNED.lock().expect("planned");
        let p = held
            .as_ref()
            .filter(|p| p.media_item_id == id)
            .ok_or("open the title's page again")?;
        p.ranked
            .get(index as usize)
            .map(|(c, _)| c.clone())
            .ok_or("that stream is no longer listed")?
    };
    let (resolver, _) = resolver(state).await?;
    let stream = resolver
        .resolve(&candidate)
        .await
        .map_err(|e| e.to_string())?;
    Ok((stream, candidate.size_bytes))
}

/// Remember where the viewer is, for resume. Called periodically and on leaving.
#[tauri::command]
#[specta::specta]
pub async fn save_position(
    state: State<'_, AppState>,
    id: i32,
    position: f64,
    duration: Option<f64>,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profiles = ProfileRepository::new(&db);
    let profile = state.profile().await?;
    // A private session keeps no place (I59).
    if crate::commands::profiles::is_private(profile) {
        return Ok(());
    }
    profiles
        .save_position(
            profile,
            &PlaybackPosition {
                media_item_id: i64::from(id),
                position_seconds: position.max(0.0) as i64,
                duration_seconds: duration.map(|d| d as i64),
                audio_language: None,
                subtitle_language: None,
            },
        )
        .await
        .map_err(|e| e.to_string())
}

/// The player left a title (Phase 15): seconds actually played, where it stopped, its
/// length. Recorded as a viewing, completed or abandoned at its point; a skim is not.
#[tauri::command]
#[specta::specta]
pub async fn end_viewing(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i32,
    played: f64,
    position: f64,
    duration: Option<f64>,
) -> Result<(), String> {
    use sinephile_taste::signals::{outcome, Outcome};
    let db = state.db().ok_or("the library is still opening")?;
    let completed = match outcome(played, position, duration) {
        Outcome::Skimmed => return Ok(()),
        Outcome::Completed => true,
        Outcome::Abandoned { .. } => false,
    };
    let me = state.profile().await?;
    // A private session keeps no history, and tells Trakt nothing (I59).
    if crate::commands::profiles::is_private(me) {
        return Ok(());
    }
    let profiles = ProfileRepository::new(&db);
    let event = profiles
        .record_viewing(me, i64::from(id), played as i64, completed, position as i64)
        .await
        .map_err(|e| e.to_string())?;
    // E5: the model follows the watch within 2 s, off the command's path.
    crate::commands::home::refresh_model(&state, me);
    // Phase 20 (rule 9): Trakt hears the stop with the exact progress, and which watch the app recorded if it counted
    // one; off the command's path, as everything Trakt is.
    let counted = if completed {
        profiles.watch_started_at(event).await.ok().flatten()
    } else {
        None
    };
    let progress = duration
        .filter(|d| *d > 0.0)
        .map_or(0.0, |d| position / d * 100.0);
    crate::commands::sync::scrobble_stop(&state, me, i64::from(id), progress, counted);
    // Phase 21: Continue watching changed, and the jump list follows it.
    tauri::async_runtime::spawn(crate::commands::desktop::refresh_jump_list(app.clone()));
    // And the Explorer extension's watched marks.
    tauri::async_runtime::spawn(crate::commands::shell::refresh_thumbnail_index(app.clone()));
    // Phase 24 (I13): the next episodes of a show kept on this PC moved on by one.
    if completed {
        tauri::async_runtime::spawn(crate::commands::season::top_up(app));
    }
    Ok(())
}

/// A light signal: "search" (a title opened from search results). Detail views are
/// recorded by `item_detail` itself.
#[tauri::command]
#[specta::specta]
pub async fn record_signal(
    state: State<'_, AppState>,
    id: i32,
    kind: String,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    if kind != "search" {
        return Err("only search signals come from the page".into());
    }
    let me = state.profile().await?;
    if crate::commands::profiles::is_private(me) {
        return Ok(());
    }
    ProfileRepository::new(&db)
        .record_signal(me, i64::from(id), &kind)
        .await
        .map_err(|e| e.to_string())
}
