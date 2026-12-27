//! What is anime, and when its next episode airs (ADR-0072).
//!
//! 1. **The list** ([`list`]), once a week: which titles are anime, what each is called and what AniList and MyAnimeList
//!    number it, asked of Wikidata, whose facts are anybody's. IMDb cannot tell anime from any other animation, so without
//!    this the half of the app made for anime has nothing to choose from.
//! 2. **One that was opened** ([`meet`]): something new is on AniList before it is on Wikidata. A drawn title nothing is
//!    known of is asked about by its name when its page is opened, and believed only when name and year are the same.
//! 3. **When it airs** ([`airing`]): asked of AniList, for shows that were opened or are followed, over all their seasons:
//!    each season is a title of its own there, and the first one ended long ago.
//!
//! AniList's own list is not copied: its terms forbid collecting it, and until 2026-12-27 this module did.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use sinephile_metadata_api::wikipedia::Wikipedia;
use sinephile_metadata_api::{AniList, Media};
use sinephile_persistence::repositories::{
    AnimeRepository, EpisodeRepository, ListedAnime, MarkedAnime, ProfileRepository,
};
use sinephile_persistence::{Db, TitleVariant};

use crate::job::JobError;
use crate::matching::{match_title, normalise, title_forms, Candidate, MatchKind, TitleIndex};

/// When the list was last asked for: days since 1970.
const LISTED_KEY: &str = "anime.listed";
/// What the last list did, for Settings.
pub const LAST_KEY: &str = "anime.last";
/// Days between lists.
const LIST_EVERY: i64 = 7;
/// The most AniList is asked about in one question.
const PER_QUESTION: usize = 50;

fn step(e: impl std::fmt::Display) -> JobError {
    JobError::step("anime", e.to_string())
}

/// Whether the list is due: a week old, or never asked for. `today` is in days since 1970.
pub async fn due(db: &Db, today: i64) -> Result<bool, JobError> {
    let last: Option<i64> = ProfileRepository::new(db)
        .setting(LISTED_KEY)
        .await
        .map_err(step)?
        .and_then(|v| v.parse().ok());
    Ok(!last.is_some_and(|last| (last..last + LIST_EVERY).contains(&today)))
}

/// Ask for the list, and put it on the catalogue. New names are left for the catch-up to make searchable. The first list
/// also puts right what was matched by name before there was one ([`crate::repair::anime_shapes`]), from IMDb's files in
/// `datasets`.
pub async fn list(
    db: &Db,
    datasets: &Path,
    wiki: &Wikipedia<'_>,
    today: i64,
) -> Result<MarkedAnime, JobError> {
    let settings = ProfileRepository::new(db);
    let first = settings.setting(LISTED_KEY).await.map_err(step)?.is_none();
    let listed = wiki.anime().await.map_err(step)?;
    if first {
        let reshaped = crate::repair::anime_shapes(db, datasets).await?;
        tracing::info!(reshaped, "anime that were the other of a film and a series");
    }
    let did = AnimeRepository::new(db)
        .mark(&listed, first)
        .await
        .map_err(step)?;
    if did.held == 0 {
        // An answer with nothing in it is one that went wrong. Asked again at the next check.
        return Err(step("Wikidata's list has nothing the catalogue has"));
    }
    let record =
        serde_json::json!({ "held": did.held, "numbered": did.numbered, "gained": did.gained });
    settings
        .set_setting(LAST_KEY, &record.to_string())
        .await
        .map_err(step)?;
    settings
        .set_setting(LISTED_KEY, &today.to_string())
        .await
        .map_err(step)?;
    Ok(did)
}

/// The list if it is due. `None` when it was not.
pub async fn keep_current(
    db: &Db,
    datasets: &Path,
    wiki: &Wikipedia<'_>,
    today: i64,
) -> Result<Option<MarkedAnime>, JobError> {
    if !due(db, today).await? {
        return Ok(None);
    }
    list(db, datasets, wiki, today).await.map(Some)
}

fn said(media: &Media) -> ListedAnime {
    let names = [
        (TitleVariant::Romaji, &media.title.romaji),
        (TitleVariant::Native, &media.title.native),
        (TitleVariant::English, &media.title.english),
    ];
    ListedAnime {
        anilist: Some(media.id),
        mal: media.id_mal,
        language: media.original_language().map(str::to_owned),
        names: names
            .into_iter()
            .filter_map(|(v, name)| Some((v, name.as_deref()?.trim().to_owned())))
            .filter(|(_, name)| !name.is_empty())
            .collect(),
        ..ListedAnime::default()
    }
}

/// Ask AniList about a title whose page is open, if it is drawn and nothing says whether it is anime. Whether it was
/// known: by the same name in the same year, of the same shape. Anything less is no answer.
pub async fn meet(db: &Db, anilist: &AniList<'_>, item: i64) -> Result<bool, JobError> {
    let repo = AnimeRepository::new(db);
    let Some(unmet) = repo.unmet(item).await.map_err(step)? else {
        return Ok(false);
    };
    let Some(media) = anilist.search(&unmet.title).await.map_err(step)? else {
        return Ok(false);
    };
    let mut index = TitleIndex::new();
    let mut names: HashSet<String> = unmet.names.into_iter().collect();
    names.insert(unmet.title);
    for title in names.into_iter().filter(|n| !normalise(n).is_empty()) {
        index.insert(Candidate {
            media_item_id: item,
            title,
            year: unmet.year,
            kind: unmet.kind.clone(),
        });
    }
    let forms = title_forms(
        media.title.romaji.as_deref(),
        media.title.english.as_deref(),
        media.title.native.as_deref(),
    );
    let film = |kind: &str| matches!(kind, "film" | "anime_film");
    let same = match_title(&index, &forms, media.season_year, Some(media.media_kind()))
        .is_ok_and(|m| m.kind == MatchKind::ExactTitleAndYear)
        && film(&unmet.kind) == film(media.media_kind());
    if !same {
        return Ok(false);
    }
    repo.meet(item, &said(&media)).await.map_err(step)
}

/// When the next episode of each of `series` airs, asked of AniList and kept. How many have one.
pub async fn airing(db: &Db, anilist: &AniList<'_>, series: &[i64]) -> Result<usize, JobError> {
    let numbers = AnimeRepository::new(db)
        .numbers(series)
        .await
        .map_err(step)?;
    let mut next: HashMap<i64, (i64, i64)> = HashMap::new();
    for some in numbers.chunks(PER_QUESTION) {
        let asked: Vec<i64> = some.iter().map(|(_, number)| *number).collect();
        for (number, airs) in anilist.next_airings(&asked).await.map_err(step)? {
            for (show, _) in some.iter().filter(|(_, n)| *n == number) {
                let at = (airs.airing_at, airs.episode);
                next.entry(*show)
                    .and_modify(|soonest| *soonest = at.min(*soonest))
                    .or_insert(at);
            }
        }
    }
    let episodes = EpisodeRepository::new(db);
    for (show, (at, episode)) in &next {
        episodes
            .set_next_airing(*show, *episode, *at)
            .await
            .map_err(step)?;
    }
    Ok(next.len())
}
