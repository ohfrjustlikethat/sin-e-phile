//! Appendix F, I30 (D85): a show IMDb splits where TMDB does not. Twin Peaks' 2017 run is a series of its own on IMDb,
//! its 18 parts that series' season 1; TMDB, and the files people keep, call them season 3 of Twin Peaks. A file named
//! `Twin.Peaks.S03E01` is placed on the 1990 series with no episode, which is honest but leaves it unplayable from its
//! episode.
//!
//! With the viewer's TMDB key, each such season is read as TMDB numbers it, each episode's IMDb id finds the
//! catalogue's episode (in whichever IMDb series it is), and the numbering is recorded under the series the files are
//! on (`EpisodeNumbering::series_id`). Identification then finds the episode (`identify::find_episode`), and the files
//! are identified again. A season the catalogue holds for the series is never asked about: a file missing there is a
//! gap, not a split.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::{Path, PathBuf};

use filename_parser::parse;
use sinephile_persistence::model::EpisodeNumbering;
use sinephile_persistence::repositories::episodes::NumberingMatch;
use sinephile_persistence::repositories::{
    AcceptedFile, EpisodeRepository, LibraryRepository, MediaRepository,
};
use sinephile_persistence::{Db, DbError, IdSource, MediaKind};

use crate::identify::Cache;
use crate::scan::{identify_file, Prober};

const SERIES_KINDS: &[&str] = &["series", "anime_series"];

/// Files placed on a series with no episode, by (series, the season their names claim): the seasons to ask about.
pub fn unplaced(files: &[AcceptedFile]) -> BTreeMap<(i64, i64), Vec<i64>> {
    let mut out: BTreeMap<(i64, i64), Vec<i64>> = BTreeMap::new();
    for a in files
        .iter()
        .filter(|a| SERIES_KINDS.contains(&a.kind.as_str()))
    {
        let name = Path::new(&a.file.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let p = parse(&name);
        if let (Some(season), Some(_)) = (p.season, p.episodes.first()) {
            out.entry((a.media_item_id, i64::from(season)))
                .or_default()
                .push(a.file.id);
        }
    }
    out
}

/// Map each split season, then identify its files again. `season_ids(series_imdb_id, season)` is TMDB's numbering of
/// that season (`Tmdb::season_imdb_ids`, through `Tmdb::find`): each episode number and its IMDb id; `None` when TMDB
/// does not know the series. Returns how many files now have their episode.
pub async fn place<F, Fut>(db: &Db, probe: Prober, season_ids: F) -> Result<usize, DbError>
where
    F: Fn(String, i64) -> Fut,
    Fut: Future<Output = Option<Vec<(i64, Option<String>)>>>,
{
    let library = LibraryRepository::new(db);
    let episodes = EpisodeRepository::new(db);
    let media = MediaRepository::new(db);
    let files = library.accepted_files().await?;
    let mut redo: BTreeSet<i64> = BTreeSet::new();
    for ((series, season), ids) in unplaced(&files) {
        let held: BTreeSet<i64> = episodes
            .seasons(series)
            .await?
            .into_iter()
            .filter_map(|(s, _)| s)
            .collect();
        if held.contains(&season) {
            continue;
        }
        // Mapped before (an earlier pass, or a file added since): identify again without asking TMDB.
        // Only TMDB's own record counts: resolve_seasonal falls back to the series' own numbering.
        let mapped = episodes
            .resolve_seasonal(series, IdSource::Tmdb, season, 1)
            .await?
            .is_some_and(|r| r.matched_by == NumberingMatch::SourceExact);
        if !mapped {
            let Some(imdb) = media.external_id(series, IdSource::Imdb.as_str()).await? else {
                continue;
            };
            let Some(numbered) = season_ids(imdb, season).await else {
                continue;
            };
            for (n, tt) in numbered {
                let Some(tt) = tt else { continue };
                let Some(item) = media.by_external_id(IdSource::Imdb, &tt).await? else {
                    continue;
                };
                if item.kind != MediaKind::Episode {
                    continue;
                }
                episodes
                    .set_numbering(&EpisodeNumbering {
                        episode_id: item.id,
                        source: IdSource::Tmdb,
                        season_number: Some(season),
                        episode_number: Some(n),
                        absolute_number: None,
                        series_id: Some(series),
                    })
                    .await?;
            }
        }
        redo.extend(ids);
    }
    if redo.is_empty() {
        return Ok(0);
    }
    let roots: BTreeMap<i64, PathBuf> = library
        .folders()
        .await?
        .into_iter()
        .map(|f| (f.id, PathBuf::from(f.path)))
        .collect();
    let cache = Cache::default();
    let mut placed = 0;
    for id in redo {
        let Some(file) = library.file(id).await? else {
            continue;
        };
        let Some(root) = file.folder_id.and_then(|f| roots.get(&f)) else {
            continue;
        };
        identify_file(db, root, &file, probe, &cache).await?;
        if let Some(m) = library.match_of(id).await? {
            let kind = media.by_id(m.media_item_id).await?.map(|i| i.kind);
            if kind == Some(MediaKind::Episode) {
                placed += 1;
            }
        }
    }
    Ok(placed)
}
