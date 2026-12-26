//! Several episodes of a show into the download queue, one after another (SPEC.md Appendix F, I13): each is asked of the
//! sources as its own page would ask, and its best copy queued. Which episodes is `sinephile_binge::season`'s rule.

use sinephile_downloads::add::{self, AddError, Copy};
use sinephile_downloads::advise::DISK_MARGIN;
use sinephile_downloads::storage;
use sinephile_persistence::Db;
use sinephile_selection::Context;
use sinephile_sources::Resolver;

use crate::{copy_for, query_for, PlayError};

/// How far it has come. `asked` is how many episodes there are to find.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fetched {
    pub asked: usize,
    pub done: usize,
    pub added: usize,
    /// The episodes no source has.
    pub missing: Vec<i64>,
    /// It stopped because the next one would not fit.
    pub full: bool,
}

/// The room there is for downloads, asked again before each one.
pub struct Room<'a> {
    pub free_disk: &'a (dyn Fn() -> u64 + Send + Sync),
    /// What the person allows downloads, in bytes, and what finished ones take of it.
    pub budget: Option<u64>,
    pub used: u64,
}

impl Room<'_> {
    async fn holds(&self, db: &Db, size: Option<u64>) -> Result<bool, PlayError> {
        let Some(size) = size else {
            return Ok(true);
        };
        let taken = add::still_to_come(db).await?;
        let free = (self.free_disk)().saturating_sub(DISK_MARGIN);
        let room = storage::room(free, self.used, self.budget).saturating_sub(taken);
        Ok(size <= room)
    }
}

/// "Twin Peaks S01E02", for the queue and for the folder on disk; a film is its title.
pub fn name(title: &str, season: Option<u32>, episode: Option<u32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{title} S{s:02}E{e:02}"),
        (None, Some(e)) => format!("{title} E{e:02}"),
        _ => title.to_string(),
    }
}

/// Find and queue each of `ids`, telling `said` after every one. One it cannot find is passed over; one that does not
/// fit ends it, because the next would leave a hole in the season.
pub async fn fetch(
    db: &Db,
    resolver: &Resolver,
    ids: &[i64],
    ctx: &Context,
    room: &Room<'_>,
    reason: &str,
    mut said: impl FnMut(&Fetched),
) -> Result<Fetched, PlayError> {
    let mut out = Fetched {
        asked: ids.len(),
        ..Fetched::default()
    };
    said(&out);
    for &id in ids {
        if add::existing(db, id).await?.is_none() {
            let query = query_for(db, id).await?;
            let copy = match copy_for(db, resolver, id, ctx.clone()).await {
                Ok(copy) => copy,
                // This one is gone from the catalogue; the others are not.
                Err(PlayError::Unknown) => None,
                Err(e) => return Err(e),
            };
            match (query, copy) {
                (Some(q), Some((candidate, stream))) => {
                    if !room.holds(db, candidate.size_bytes).await? {
                        out.full = true;
                        said(&out);
                        return Ok(out);
                    }
                    let added = add::add(
                        db,
                        Copy {
                            media_item_id: id,
                            title: &name(&q.title, q.season, q.episode),
                            stream: &stream,
                            size_bytes: candidate.size_bytes,
                            not_before: None,
                            reason: Some(reason),
                        },
                    )
                    .await;
                    match added {
                        Ok(_) => out.added += 1,
                        Err(AddError::Db(e)) => return Err(e.into()),
                        Err(AddError::NotFetched) => out.missing.push(id),
                    }
                }
                _ => out.missing.push(id),
            }
        }
        out.done += 1;
        said(&out);
    }
    Ok(out)
}
