//! What is on somebody's television channels that they would like (SPEC.md Phase 25): the guide's films and shows that
//! are in the catalogue, by their taste.
//!
//! The same measure as Home's: closeness to the nearest part of a taste, and how widely seen. Films they have met
//! already are left out, and shows they have are not: what is on is another episode of one.

use std::collections::HashSet;

use sinephile_persistence::repositories::MediaRepository;
use sinephile_persistence::{Db, DbError, MediaKind};
use sinephile_search_engine::Semantic;

use crate::model::{rank, signals, ModelCache, POPULARITY_PRIOR};
use crate::modes::Mode;

/// A title on some channel: its id, its direction when the meaning index has one, and its votes.
type Shown = (i64, Option<Vec<f32>>, i64);

/// The best `k` of `ids` for this profile, the best first. `today` is days since 1970.
#[allow(clippy::too_many_arguments)]
pub async fn best(
    db: &Db,
    semantic: Option<&mut Semantic>,
    profile: i64,
    kids: bool,
    cache: &ModelCache,
    today: f64,
    ids: &[i64],
    k: usize,
) -> Result<Vec<i64>, DbError> {
    let media = MediaRepository::new(db);
    let mut ids: Vec<i64> = ids.to_vec();
    if kids {
        let allowed = media.suitable_for_children(&ids).await?;
        ids.retain(|id| allowed.contains(id));
    }
    let shows: HashSet<i64> = media
        .cards(&ids)
        .await?
        .into_iter()
        .filter(|c| matches!(c.kind, MediaKind::Series | MediaKind::AnimeSeries))
        .map(|c| c.id)
        .collect();
    let votes = media.votes_of(&ids).await?;
    let (modes, met) = match &semantic {
        Some(s) => cache.get(db, s, profile, today).await?,
        None => {
            let met = signals(db, profile, today).await?;
            (Vec::new(), met.into_iter().map(|(id, _, _)| id).collect())
        }
    };
    let direction = |id: i64| -> Option<Vec<f32>> {
        let v = semantic.as_ref()?.index.vector(id)?;
        Some(v.iter().map(|x| f32::from(*x)).collect())
    };
    let shown: Vec<Shown> = ids
        .into_iter()
        .filter(|id| shows.contains(id) || !met.contains(id))
        .map(|id| (id, direction(id), votes.get(&id).copied().unwrap_or(0)))
        .collect();
    Ok(order(&modes, shown, k))
}

/// By taste, then what has no direction by how widely seen; by that alone when no taste is known yet.
fn order(modes: &[Mode], shown: Vec<Shown>, k: usize) -> Vec<i64> {
    let most = shown.iter().map(|s| s.2).max().unwrap_or(0);
    let (mut near, mut rest) = (Vec::new(), Vec::new());
    for (id, direction, votes) in shown {
        match direction.filter(|_| !modes.is_empty()) {
            Some(v) => near.push((id, v, votes)),
            None => rest.push((id, votes)),
        }
    }
    rest.sort_by_key(|(id, votes)| (std::cmp::Reverse(*votes), *id));
    let mut out = rank(modes, &near, most, POPULARITY_PRIOR, k);
    out.extend(rest.into_iter().map(|(id, _)| id));
    out.truncate(k);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sinephile_persistence::repositories::ProfileRepository;
    use sinephile_persistence::NewMediaItem;

    #[test]
    fn taste_decides_and_how_widely_seen_where_there_is_none() {
        let taste = [Mode {
            direction: vec![1.0, 0.0],
            weight: 1.0,
            members: vec![],
        }];
        let shown = vec![
            (1, Some(vec![0.0, 1.0]), 500_000),
            (2, Some(vec![1.0, 0.0]), 2_000),
            (3, None, 900_000),
            (4, None, 10),
        ];
        assert_eq!(order(&taste, shown.clone(), 9), [2, 1, 3, 4]);
        assert_eq!(order(&[], shown.clone(), 9), [3, 1, 2, 4]);
        assert_eq!(order(&taste, shown, 1), [2]);
    }

    #[tokio::test]
    async fn a_film_already_met_is_left_out_and_a_show_is_not() {
        let db = Db::in_memory().await.expect("open");
        let media = MediaRepository::new(&db);
        let mut ids = Vec::new();
        for (kind, title, votes) in [
            (MediaKind::Film, "Met", 90_000),
            (MediaKind::Film, "New", 5_000),
            (MediaKind::Series, "Followed", 40_000),
        ] {
            let new = NewMediaItem {
                kind: Some(kind),
                rating_votes: Some(votes),
                ..NewMediaItem::film(title, 2001)
            };
            ids.push(media.insert(&new).await.expect("a title"));
        }
        let profiles = ProfileRepository::new(&db);
        let me = profiles.create("Ann", true).await.expect("a profile");
        for id in [ids[0], ids[2]] {
            profiles
                .record_viewing(me, id, 5_000, true, 5_000)
                .await
                .expect("watched");
        }
        let cache = ModelCache::default();
        let found = best(&db, None, me, false, &cache, 0.0, &ids, 9)
            .await
            .expect("ranked");
        assert_eq!(found, [ids[2], ids[1]]);
        // Nothing here is filed as for children, so nothing is offered to one.
        let found = best(&db, None, me, true, &cache, 0.0, &ids, 9)
            .await
            .expect("ranked");
        assert!(found.is_empty());
    }
}
