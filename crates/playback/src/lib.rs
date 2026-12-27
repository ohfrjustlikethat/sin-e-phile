//! From a catalogue item to something playing — SPEC.md Phase 8: "Wire search → detail
//! → resolve → play end to end."
//!
//! [`plan`] does everything up to the first frame: build the query from the catalogue,
//! ask every source, rank what comes back, resolve candidates in order until one works,
//! turn a torrent into a local stream, and look up where the viewer left off. The detail
//! page calls it **when it opens**, not when Play is pressed: the sources are asked and a
//! torrent's peers are found while the viewer reads, so Play has nothing left to wait
//! for (Phase 7 E1, carried here).
//!
//! The order candidates are tried in is `sinephile_selection`'s: every candidate is
//! scored against what this machine plays and what the viewer chose (SPEC.md Phase 9).

use std::sync::Arc;

pub mod fallback;
pub mod season;

use sinephile_persistence::repositories::{
    AvailabilityRepository, EpisodeRepository, MediaRepository, ProfileRepository,
};
use sinephile_persistence::{Db, DbError, MediaKind};
pub use sinephile_selection::{Context, Machine, Offers, Score};
use sinephile_sources::{registry, Resolver};
use sinephile_torrent::play::{target, Target};
use sinephile_torrent::{Engine, StreamServer, Wanted};
use source_protocol::{Elsewhere, ExternalIds, MediaKind as Kind, MediaQuery, SourceCandidate};

#[derive(Debug, thiserror::Error)]
pub enum PlayError {
    #[error("this is not in the catalogue")]
    Unknown,
    #[error("none of your sources has this")]
    NoSources,
    #[error("found {0} sources, but none could be opened: {1}")]
    NothingPlayable(usize, String),
    #[error("{0}")]
    Store(#[from] DbError),
}

/// Everything the player needs, decided before Play is pressed.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayPlan {
    pub media_item_id: i64,
    pub title: String,
    /// The address or path the player opens.
    pub open: String,
    /// Where the viewer left off, if they did.
    pub start: Option<f64>,
    /// The source's name for the "playing from …" line.
    pub backend: String,
    /// How many candidates the sources offered.
    pub offered: usize,
    /// Why this copy: its score, term by term.
    pub score: Score,
    /// The languages and qualities the viewer can choose between.
    pub offers: Offers,
    /// The film's own language, if the catalogue knows it: what tells an original
    /// soundtrack from a dub.
    pub original_language: Option<String>,
    /// Every candidate, best first, with its score: for the expert panel and fallback.
    pub ranked: Vec<(SourceCandidate, Score)>,
    /// Which of `ranked` is the one that opens.
    pub chosen: usize,
    /// What the chosen one resolved to: for a torrent, the hash a download would fetch.
    pub stream: Option<source_protocol::PlayableStream>,
    /// The catalogue's runtime, minutes, when it knows it.
    pub runtime_minutes: Option<u32>,
}

impl PlayPlan {
    /// What to fall back to, in order: every honest copy ranked below the chosen one.
    /// A sunk copy is never tried, even last: a fake is worse than "nothing would start".
    pub fn fallbacks(&self) -> Vec<SourceCandidate> {
        self.ranked
            .iter()
            .skip(self.chosen + 1)
            .filter(|(_, s)| s.sunk.is_none())
            .map(|(c, _)| c.clone())
            .collect()
    }
}

/// The catalogue item as the query sources receive.
pub async fn query_for(db: &Db, media_item_id: i64) -> Result<Option<MediaQuery>, DbError> {
    let media = MediaRepository::new(db);
    let Some(item) = media.by_id(media_item_id).await? else {
        return Ok(None);
    };
    // An episode is asked for as its series plus season and episode: that is how
    // sources know it ("Show S02E05"), not by the episode's own title.
    if item.kind == MediaKind::Episode {
        if let Some((series_id, season, episode)) =
            EpisodeRepository::new(db).placement(media_item_id).await?
        {
            if let Some(series) = media.by_id(series_id).await? {
                return Ok(Some(MediaQuery {
                    form: None,
                    kind: Kind::Episode,
                    title: series.primary_title,
                    year: series.release_year.and_then(|y| u16::try_from(y).ok()),
                    ids: ids_of(&media, series_id).await?,
                    season: season.and_then(|n| u32::try_from(n).ok()),
                    episode: episode.and_then(|n| u32::try_from(n).ok()),
                }));
            }
        }
    }
    let kind = match item.kind {
        MediaKind::Episode => Kind::Episode,
        _ => Kind::Film,
    };
    Ok(Some(MediaQuery {
        form: None,
        kind,
        title: item.primary_title,
        year: item.release_year.and_then(|y| u16::try_from(y).ok()),
        ids: ids_of(&media, media_item_id).await?,
        season: None,
        episode: None,
    }))
}

/// Where else a title can be watched, as the person's add-ons say (ADR-0069). A show is asked about by its first
/// episode, which is how add-ons know shows; the page they name is the show's.
pub async fn elsewhere(
    db: &Db,
    ctx: &sinephile_sources::backends::Context,
    media_item_id: i64,
) -> Result<Vec<Elsewhere>, DbError> {
    let Some(mut query) = query_for(db, media_item_id).await? else {
        return Ok(Vec::new());
    };
    let item = MediaRepository::new(db).by_id(media_item_id).await?;
    if item.is_some_and(|m| matches!(m.kind, MediaKind::Series | MediaKind::AnimeSeries)) {
        query.kind = Kind::Episode;
        (query.season, query.episode) = (Some(1), Some(1));
    }
    sinephile_sources::elsewhere::ask(db, ctx.untrusted_http.clone(), &ctx.addons, &query).await
}

async fn ids_of(media: &MediaRepository<'_>, id: i64) -> Result<ExternalIds, DbError> {
    Ok(ExternalIds {
        imdb: media.external_id(id, "imdb").await?,
        tmdb: media
            .external_id(id, "tmdb")
            .await?
            .and_then(|v| v.parse().ok()),
        anilist: media
            .external_id(id, "anilist")
            .await?
            .and_then(|v| v.parse().ok()),
    })
}

/// Resolve one candidate to what the player opens: a URL, or a path. A torrent becomes
/// the local streaming server's address, which needs the engine.
pub(crate) async fn target_for(
    resolver: &Resolver,
    torrent: Option<(&Arc<Engine>, &StreamServer)>,
    candidate: &SourceCandidate,
) -> Result<String, String> {
    resolved(resolver, torrent, candidate)
        .await
        .map(|(open, _)| open)
}

/// [`target_for`], keeping what the candidate resolved to: what Play opens (a torrent
/// starts streaming), and the stream itself (what a download fetches). Public for the
/// streams panel, where any candidate can be played or downloaded (Phase 16).
pub async fn resolved(
    resolver: &Resolver,
    torrent: Option<(&Arc<Engine>, &StreamServer)>,
    candidate: &SourceCandidate,
) -> Result<(String, source_protocol::PlayableStream), String> {
    use source_protocol::PlayableStream;
    let stream = resolver
        .resolve(candidate)
        .await
        .map_err(|e| e.to_string())?;
    let opened = match (&stream, torrent) {
        (PlayableStream::Torrent { .. }, None) => {
            return Err("a torrent, but the torrent engine is not running".into())
        }
        (_, Some((engine, server))) => {
            let opened = target(engine, server, &stream, Wanted::default()).await;
            // A stream just opened: the cache keeps to its cap, never removing this one
            // (ADR-0057).
            if let (Ok(_), PlayableStream::Torrent { info_hash, .. }) = (&opened, &stream) {
                let engine = engine.clone();
                let playing = vec![info_hash.to_ascii_lowercase()];
                tokio::spawn(async move {
                    if let Err(error) = engine.trim_streams(&playing, false).await {
                        tracing::warn!(%error, "the stream cache could not be trimmed");
                    }
                });
            }
            opened
        }
        (PlayableStream::Http { url, .. }, None) => Ok(Target::Url(url.clone())),
        (PlayableStream::File { path }, None) => Ok(Target::File(path.into())),
        (PlayableStream::Pages { .. }, None) => return Err("something to read, not to play".into()),
    };
    let open = match opened.map_err(|e| e.to_string())? {
        Target::Url(u) => u,
        Target::File(p) => p.to_string_lossy().into_owned(),
    };
    Ok((open, stream))
}

/// What this machine plays well, from what `tiers.rs` permits and found (Appendix F, I19): the codecs its GPU decodes,
/// once asked (`decoders`), and whether a display is in HDR mode. Until the decoders are known, the cautious guess:
/// H.265 with hardware decode, AV1 not, which costs a little ranking, never a stutter.
pub fn machine(
    high_res_playback: bool,
    hardware_decode: bool,
    decoders: Option<sinephile_tiers::Codecs>,
    hdr_display: bool,
) -> Machine {
    Machine {
        max_resolution: if high_res_playback {
            source_protocol::Resolution::Uhd
        } else {
            source_protocol::Resolution::FullHd
        },
        hevc: decoders.map_or(hardware_decode, |c| c.hevc),
        av1: decoders.is_some_and(|c| c.av1),
        hdr_display,
    }
}

/// Where to start: the saved position, unless it is in the first 10 seconds (start
/// over) or the last 3 minutes (it was finished).
pub fn resume_from(position: i64, duration: Option<i64>) -> Option<f64> {
    if position < 10 {
        return None;
    }
    if let Some(d) = duration {
        if d > 0 && position > d - 180 {
            return None;
        }
    }
    Some(position as f64)
}

/// Seconds since 1970, now.
fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

use sinephile_persistence::time::iso_of;

/// Titles the daily check asks about at one launch, and how long an answer stays current (docs/specs/smart-views.md).
pub const CHECK_PER_LAUNCH: i64 = 12;
pub const CHECK_EVERY_SECS: i64 = 7 * 86_400;

/// The daily check of listed titles (Phase 20, 20.2): asks the sources, as a title's page does, about up to `limit`
/// titles on any profile's lists that were never asked or not within [`CHECK_EVERY_SECS`] of `now`, one at a time with
/// `pause` between, and records each answer. Asking only, never resolving or starting a stream. How many were asked.
pub async fn check_listed(
    db: &Db,
    resolver: &Resolver,
    now: i64,
    limit: i64,
    pause: std::time::Duration,
) -> Result<usize, PlayError> {
    let due = AvailabilityRepository::new(db)
        .due(&iso_of(now - CHECK_EVERY_SECS), limit)
        .await?;
    ask_about(db, resolver, &due, now, pause).await
}

/// Ask the sources about these titles, as a title's page does, one at a time with `pause` between, and record each
/// answer at `now`. Asking only, never resolving or starting a stream. How many were asked (a title the catalogue
/// cannot describe is skipped).
pub async fn ask_about(
    db: &Db,
    resolver: &Resolver,
    ids: &[i64],
    now: i64,
    pause: std::time::Duration,
) -> Result<usize, PlayError> {
    let mut asked = 0;
    for &id in ids {
        let Some(query) = query_for(db, id).await? else {
            continue;
        };
        if asked > 0 {
            tokio::time::sleep(pause).await;
        }
        let found = resolver.find_all(&query).await;
        registry::record(db, &found.outcomes).await?;
        AvailabilityRepository::new(db)
            .record(id, found.candidates.len() as i64, &iso_of(now))
            .await?;
        asked += 1;
    }
    Ok(asked)
}

/// The app setting that turns the daily check off ("off"), and the one that records when it last ran.
pub const CHECK_SETTING: &str = "lists.check_sources";
pub const CHECKED_SETTING: &str = "lists.sources_checked_at";
/// The daily check runs at most this often; the launch loop asks hourly.
pub const CHECK_GAP_SECS: i64 = 20 * 3_600;

/// The daily check, once a day: [`check_listed`] for [`CHECK_PER_LAUNCH`] titles, unless the person turned it off or it
/// ran within [`CHECK_GAP_SECS`]. When it runs, the time is recorded first, so a failure is not retried every hour.
/// How many were asked, or `None` when it did not run.
pub async fn daily_check(
    db: &Db,
    resolver: &Resolver,
    now: i64,
    pause: std::time::Duration,
) -> Result<Option<usize>, PlayError> {
    let settings = ProfileRepository::new(db);
    if settings.setting(CHECK_SETTING).await?.as_deref() == Some("off") {
        return Ok(None);
    }
    let last = settings
        .setting(CHECKED_SETTING)
        .await?
        .as_deref()
        .and_then(sinephile_persistence::time::secs_of);
    if last.is_some_and(|t| now - t < CHECK_GAP_SECS) {
        return Ok(None);
    }
    settings.set_setting(CHECKED_SETTING, &iso_of(now)).await?;
    check_listed(db, resolver, now, CHECK_PER_LAUNCH, pause)
        .await
        .map(Some)
}

/// The copy a download of `media_item_id` would fetch: the best one that is not a fake and is not on this PC already,
/// resolved but not opened, so nothing of it moves until its turn in the queue (Appendix F, I13: a season's episodes
/// are chosen one after another). `None` when no source has one.
pub async fn copy_for(
    db: &Db,
    resolver: &Resolver,
    media_item_id: i64,
    mut ctx: Context,
) -> Result<Option<(SourceCandidate, source_protocol::PlayableStream)>, PlayError> {
    let query = query_for(db, media_item_id)
        .await?
        .ok_or(PlayError::Unknown)?;
    ctx.runtime_minutes = MediaRepository::new(db)
        .by_id(media_item_id)
        .await?
        .and_then(|i| i.runtime_minutes)
        .and_then(|m| u32::try_from(m).ok());
    let found = resolver.find_all(&query).await;
    registry::record(db, &found.outcomes).await?;
    AvailabilityRepository::new(db)
        .record(
            media_item_id,
            found.candidates.len() as i64,
            &iso_of(now_secs()),
        )
        .await?;
    for (candidate, score) in sinephile_selection::rank(found.candidates, &ctx) {
        if score.sunk.is_some() || candidate.transport == source_protocol::Transport::Local {
            continue;
        }
        match resolver.resolve(&candidate).await {
            Ok(source_protocol::PlayableStream::File { .. }) => {}
            Ok(stream) => return Ok(Some((candidate, stream))),
            Err(error) => {
                tracing::info!(%error, from = candidate.provenance.backend, "a copy did not resolve")
            }
        }
    }
    Ok(None)
}

/// [`plan_with`] on a Tier 0 machine with nothing chosen.
pub async fn plan(
    db: &Db,
    resolver: &Resolver,
    torrent: Option<(&Arc<Engine>, &StreamServer)>,
    media_item_id: i64,
) -> Result<PlayPlan, PlayError> {
    plan_with(db, resolver, torrent, media_item_id, Context::default()).await
}

/// See the module note. `torrent` is the engine and its server, for a candidate that is
/// a swarm; `None` skips swarms (the engine could not start). `ctx` says what the
/// machine plays and what the viewer chose; the catalogue's runtime is filled in here.
pub async fn plan_with(
    db: &Db,
    resolver: &Resolver,
    torrent: Option<(&Arc<Engine>, &StreamServer)>,
    media_item_id: i64,
    ctx: Context,
) -> Result<PlayPlan, PlayError> {
    plan_as(db, resolver, torrent, media_item_id, ctx, None).await
}

/// [`plan_with`] for one profile: its resume position is the one used (Phase 14).
/// `None` is the default profile.
pub async fn plan_as(
    db: &Db,
    resolver: &Resolver,
    torrent: Option<(&Arc<Engine>, &StreamServer)>,
    media_item_id: i64,
    mut ctx: Context,
    profile: Option<i64>,
) -> Result<PlayPlan, PlayError> {
    let query = query_for(db, media_item_id)
        .await?
        .ok_or(PlayError::Unknown)?;
    let item = MediaRepository::new(db).by_id(media_item_id).await?;
    ctx.runtime_minutes = item
        .as_ref()
        .and_then(|i| i.runtime_minutes)
        .and_then(|m| u32::try_from(m).ok());
    let original_language = item.and_then(|i| i.original_language);
    let found = resolver.find_all(&query).await;
    registry::record(db, &found.outcomes).await?;
    // What the sources offered, for the lists' views (Phase 20, docs/specs/smart-views.md).
    AvailabilityRepository::new(db)
        .record(
            media_item_id,
            found.candidates.len() as i64,
            &iso_of(now_secs()),
        )
        .await?;
    let ranked = sinephile_selection::rank(found.candidates, &ctx);
    if ranked.is_empty() {
        return Err(PlayError::NoSources);
    }
    let offered = ranked.len();
    let offers = sinephile_selection::offers(&ranked);
    let mut reasons = Vec::new();
    for (chosen, (candidate, score)) in ranked.iter().enumerate() {
        let (open, stream) = match resolved(resolver, torrent, candidate).await {
            Ok(r) => r,
            Err(e) => {
                reasons.push(format!("{}: {e}", candidate.provenance.backend));
                continue;
            }
        };
        let profile = match profile {
            Some(p) => p,
            None => ProfileRepository::new(db).ensure_default().await?,
        };
        let start = ProfileRepository::new(db)
            .position(profile, media_item_id)
            .await?
            .and_then(|p| resume_from(p.position_seconds, p.duration_seconds));
        return Ok(PlayPlan {
            media_item_id,
            title: query.title,
            open,
            start,
            backend: candidate.provenance.backend.clone(),
            offered,
            score: score.clone(),
            offers,
            original_language,
            chosen,
            ranked,
            stream: Some(stream),
            runtime_minutes: ctx.runtime_minutes,
        });
    }
    Err(PlayError::NothingPlayable(offered, reasons.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_without_high_res_playback_tops_out_at_1080p() {
        use source_protocol::Resolution;
        assert_eq!(
            machine(false, true, None, false).max_resolution,
            Resolution::FullHd
        );
        assert_eq!(
            machine(true, true, None, false).max_resolution,
            Resolution::Uhd
        );
        assert!(!machine(true, false, None, false).hevc);
        // I19: before the decoders are asked, the cautious guess; after, what the GPU said.
        let guess = machine(true, true, None, false);
        assert!(guess.hevc && !guess.av1 && !guess.hdr_display);
        let gpu = sinephile_tiers::Codecs {
            hevc: false,
            av1: true,
        };
        let asked = machine(true, true, Some(gpu), true);
        assert!(!asked.hevc && asked.av1 && asked.hdr_display);
    }

    #[test]
    fn resume_skips_the_first_seconds_and_the_credits() {
        assert_eq!(resume_from(5, Some(6000)), None, "barely started");
        assert_eq!(resume_from(1800, Some(6000)), Some(1800.0));
        assert_eq!(resume_from(5900, Some(6000)), None, "finished");
        assert_eq!(resume_from(1800, None), Some(1800.0));
    }
}
