//! Asking a list which of its channels are there, so that nobody finds out by waiting (Phase 25, E5). It is done when
//! somebody asks for it: a service sees it as so many streams opened, and counts them.

use std::collections::HashMap;

use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use sinephile_persistence::repositories::live::{LiveRepository, LiveSource};
use sinephile_persistence::Db;

use crate::bring::{self, BringError};
use crate::fetch;
use crate::plays::Play;

/// So many of a service's channels are asked together, or fewer where it allows fewer.
const TOGETHER: i64 = 4;

/// How far it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Far {
    pub done: usize,
    pub all: usize,
    pub dead: usize,
}

/// How many of a source's channels may be asked at a time, when `used` of its streams are being watched or recorded.
pub fn room(source: &LiveSource, used: i64) -> usize {
    let free = source.at_once.map_or(TOGETHER, |n| n - used);
    usize::try_from(free.clamp(0, TOGETHER)).unwrap_or(0)
}

/// Ask `ids`, and mark each. `used` is how many streams of a source are in use, by its id. `tell` hears of each, and
/// says whether to go on.
pub async fn check(
    db: &Db,
    client: &Client,
    ids: &[i64],
    used: &HashMap<i64, i64>,
    now: i64,
    mut tell: impl FnMut(Far) -> bool,
) -> Result<Far, BringError> {
    let repo = LiveRepository::new(db);
    let mut far = Far {
        all: ids.len(),
        ..Far::default()
    };
    let mut of: HashMap<i64, Vec<(i64, String)>> = HashMap::new();
    for id in ids {
        if let Some(c) = repo.channel(0, *id).await? {
            of.entry(c.source_id).or_default().push((c.id, c.known_by));
        }
    }
    for source in repo.sources().await? {
        let Some(mine) = of.remove(&source.id) else {
            continue;
        };
        let together = room(&source, used.get(&source.id).copied().unwrap_or(0));
        let count = mine.len();
        let plays = bring::plays(db, source.id).await?;
        let known = mine.into_iter().filter_map(|(id, known_by)| {
            // Its own copy: the asking goes on beside this loop, on whatever thread is free.
            let play = plays.channels.get(&known_by)?.clone();
            Some((id, play))
        });
        let known: Vec<_> = known.collect();
        // Not asked at all: its streams are all in use, or its list lost them since.
        far.done += count - if together == 0 { 0 } else { known.len() };
        if together == 0 {
            continue;
        }
        let ask = |(id, play): (i64, Play)| async move { (id, fetch::answer(client, &play).await) };
        let mut answers = stream::iter(known).map(ask).buffer_unordered(together);
        while let Some((id, answer)) = answers.next().await {
            far.done += 1;
            if let Some(answer) = answer.filter(|a| !a.busy()) {
                let why = answer.why();
                far.dead += usize::from(why.is_some());
                repo.mark(id, why.as_deref().map(|w| (w, now))).await?;
            }
            if !tell(far) {
                return Ok(far);
            }
        }
    }
    Ok(far)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bring::Where;
    use crate::fetch::tests::{service, television, Says};
    use sinephile_persistence::repositories::live::{ChannelsAsked, LiveChannel};

    async fn listed(db: &Db) -> Vec<LiveChannel> {
        let asked = ChannelsAsked::default();
        let found = LiveRepository::new(db).channels(&asked, 0, 100).await;
        found.expect("channels").1
    }

    #[tokio::test]
    async fn the_dead_are_marked_and_the_busy_are_not() {
        let s = service(vec![
            ("/there", Says::Endless(television())),
            ("/busy", Says::Status(509)),
            (
                "/list",
                Says::Text(
                    "#EXTM3U\n#EXTINF:-1,There\nthere\n#EXTINF:-1,Gone\ngone\n#EXTINF:-1,Busy\nbusy\n",
                ),
            ),
        ]);
        let db = Db::in_memory().await.expect("open");
        let client = fetch::client();
        let place = Where::typed(&format!("{}/list", s.at)).expect("an address");
        let read = bring::read(&client, &place).await.expect("read");
        let source = bring::add(&db, &place, "Mine", None, read, 5)
            .await
            .expect("added");
        let ids: Vec<i64> = listed(&db).await.iter().map(|c| c.id).collect();
        let mut told = Vec::new();
        let free = HashMap::new();
        let far = check(&db, &client, &ids, &free, 9, |f| {
            told.push(f.done);
            true
        });
        let far = far.await.expect("asked");
        assert_eq!((far.done, far.all, far.dead), (3, 3, 1));
        assert_eq!(told, [1, 2, 3]);
        let after = listed(&db).await;
        let dead: Vec<_> = after.iter().map(|c| c.dead_at).collect();
        assert_eq!(dead, [None, Some(9), None]);
        assert!(after[1]
            .dead_why
            .as_deref()
            .is_some_and(|w| w.contains("no longer")));

        // Stopped after the first.
        let far = check(&db, &client, &ids, &HashMap::new(), 9, |_| false).await;
        assert_eq!(far.expect("asked").done, 1);

        // A service whose only stream is being watched is left alone.
        let repo = LiveRepository::new(&db);
        repo.set_standing(source, Some(1), None).await.expect("set");
        s.heard.lock().expect("heard").clear();
        let used = HashMap::from([(source, 1)]);
        let far = check(&db, &client, &ids, &used, 9, |_| true).await;
        assert_eq!(far.expect("asked").done, 3);
        assert!(s.heard.lock().expect("heard").is_empty());
    }

    #[test]
    fn no_more_are_asked_than_the_service_allows() {
        let of = |at_once| LiveSource {
            at_once,
            ..LiveSource::default()
        };
        assert_eq!(room(&of(None), 0), 4);
        assert_eq!(room(&of(None), 2), 4);
        assert_eq!(room(&of(Some(2)), 0), 2);
        assert_eq!(room(&of(Some(2)), 1), 1);
        assert_eq!(room(&of(Some(1)), 3), 0);
        assert_eq!(room(&of(Some(50)), 0), 4);
    }
}
