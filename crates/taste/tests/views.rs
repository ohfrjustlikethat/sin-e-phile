//! Smart views (Phase 20, 20.2): each rule of docs/specs/smart-views.md, section 2.

use sinephile_taste::views::{
    available_now, by_mood, hard_to_find, newly_available, short_enough, tonight_limit,
    Availability, Facts, Shown, Why, BEDTIME, LATE_MAX, TONIGHT_MAX,
};

const DAY: i64 = 86_400;
const NOW: i64 = 1_800_000_000;

fn title(id: i64, place: usize) -> Facts {
    Facts {
        id,
        place,
        ..Facts::default()
    }
}

fn ids(v: &[Shown]) -> Vec<i64> {
    v.iter().map(|s| s.id).collect()
}

fn asked(streams: i64, days_ago: i64) -> Option<Availability> {
    Some(Availability {
        streams,
        checked_at: NOW - days_ago * DAY,
        became_at: None,
    })
}

#[test]
fn available_now_is_what_plays_without_a_search_this_pcs_first() {
    let list = vec![
        Facts {
            availability: asked(3, 2),
            ..title(1, 0)
        },
        Facts {
            availability: asked(3, 9),
            ..title(2, 1)
        }, // asked too long ago
        Facts {
            playable_now: true,
            priority: 2,
            ..title(3, 2)
        },
        Facts {
            on_this_pc: true,
            ..title(4, 3)
        },
        Facts {
            availability: asked(0, 1),
            ..title(5, 4)
        },
        Facts {
            downloaded: true,
            ..title(6, 5)
        },
    ];
    let v = available_now(&list, NOW);
    assert_eq!(ids(&v), vec![4, 6, 3, 1]);
    assert_eq!(v[0].why, Why::OnThisPc);
    assert_eq!(v[1].why, Why::Downloaded);
    assert_eq!(v[2].why, Why::FreeToStream);
    assert_eq!(
        v[3].why,
        Why::Sources {
            streams: 3,
            checked_at: NOW - 2 * DAY
        }
    );
}

#[test]
fn hard_to_find_is_asked_and_unfound_and_never_what_plays_here() {
    let list = vec![
        Facts {
            availability: asked(0, 3),
            ..title(1, 0)
        },
        Facts {
            availability: asked(0, 10),
            priority: 1,
            ..title(2, 1)
        },
        Facts {
            availability: asked(0, 40),
            ..title(3, 2)
        }, // too old to trust
        Facts {
            availability: asked(2, 1),
            ..title(4, 3)
        },
        Facts {
            availability: asked(0, 1),
            on_this_pc: true,
            ..title(5, 4)
        },
        title(6, 5), // never asked: not hard, unknown
        Facts {
            availability: asked(0, 20),
            ..title(7, 6)
        },
    ];
    let v = hard_to_find(&list, NOW);
    // Priority first, then the longest unfound.
    assert_eq!(ids(&v), vec![2, 7, 1]);
    assert_eq!(
        v[1].why,
        Why::NoSource {
            checked_at: NOW - 20 * DAY
        }
    );
}

#[test]
fn tonight_runs_to_bedtime_capped_and_late_means_short() {
    assert_eq!(tonight_limit(21 * 60 + 30, BEDTIME), 120);
    assert_eq!(tonight_limit(10 * 60, BEDTIME), TONIGHT_MAX);
    assert_eq!(tonight_limit(23 * 60, BEDTIME), LATE_MAX); // under an hour left
    assert_eq!(tonight_limit(23 * 60 + 45, BEDTIME), LATE_MAX); // past it
    assert_eq!(tonight_limit(2 * 60, BEDTIME), LATE_MAX); // still last night
}

#[test]
fn short_enough_fits_by_priority_then_the_longest_and_counts_the_unknown() {
    let list = vec![
        Facts {
            runtime_minutes: Some(94),
            ..title(1, 0)
        },
        Facts {
            runtime_minutes: Some(121),
            ..title(2, 1)
        },
        Facts {
            runtime_minutes: Some(118),
            ..title(3, 2)
        },
        Facts {
            runtime_minutes: Some(80),
            priority: 3,
            ..title(4, 3)
        },
        Facts {
            runtime_minutes: None,
            ..title(5, 4)
        },
        Facts {
            runtime_minutes: Some(0),
            ..title(6, 5)
        },
    ];
    let (v, unknown) = short_enough(&list, 21 * 60 + 30, BEDTIME); // 120 minutes left
    assert_eq!(ids(&v), vec![4, 3, 1]);
    assert_eq!(unknown, 1);
    assert_eq!(
        v[1].why,
        Why::FitsTonight {
            minutes: 118,
            done_by: 23 * 60 + 28
        }
    );
    // Past midnight the clock wraps.
    let (late, _) = short_enough(&list, 23 * 60 + 50, BEDTIME);
    assert_eq!(
        late[0].why,
        Why::FitsTonight {
            minutes: 80,
            done_by: 70
        }
    );
}

#[test]
fn a_mood_takes_what_is_as_close_as_its_cut_within_its_length_and_through_its_gate() {
    use sinephile_taste::mood::MOODS;
    let slow = MOODS.iter().find(|m| m.key == "mood_slow").unwrap();
    let tense = MOODS.iter().find(|m| m.key == "mood_tense").unwrap();
    let g = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let list = vec![
        Facts {
            closeness: Some(0.62),
            runtime_minutes: Some(95),
            genres: g(&["Drama", "Thriller"]),
            ..title(1, 0)
        },
        Facts {
            closeness: Some(0.71),
            runtime_minutes: Some(130),
            genres: g(&["Drama", "Romance"]),
            ..title(2, 1)
        },
        Facts {
            closeness: Some(0.40),
            runtime_minutes: Some(90),
            genres: g(&["Drama"]),
            ..title(3, 2)
        },
        Facts {
            closeness: None,
            runtime_minutes: Some(90),
            genres: g(&["Drama"]),
            ..title(4, 3)
        },
        Facts {
            closeness: Some(0.66),
            runtime_minutes: None,
            genres: g(&["Animation", "Family"]),
            ..title(5, 4)
        },
        Facts {
            closeness: Some(0.80),
            runtime_minutes: Some(88),
            genres: g(&["Comedy", "Drama"]),
            ..title(6, 5)
        },
    ];
    // Slow and beautiful: no thriller (1), no comedy (6), whatever their meaning says.
    assert_eq!(ids(&by_mood(&list, 0.55, slow)), vec![2, 5]);
    // Tense, under 100 minutes: the length counts, no runtime cannot be shown to fit, and it needs a thriller's genre.
    assert_eq!(ids(&by_mood(&list, 0.55, tense)), vec![1]);
}

#[test]
fn newly_available_is_found_lately_the_newest_first() {
    let found = |days_ago: i64| {
        Some(Availability {
            streams: 2,
            checked_at: NOW,
            became_at: Some(NOW - days_ago * DAY),
        })
    };
    let list = vec![
        Facts {
            availability: found(3),
            ..title(1, 0)
        },
        Facts {
            availability: found(20),
            ..title(2, 1)
        },
        Facts {
            availability: found(1),
            ..title(3, 2)
        },
        Facts {
            availability: asked(2, 1),
            ..title(4, 3)
        },
    ];
    let v = newly_available(&list, NOW);
    assert_eq!(ids(&v), vec![3, 1]);
    assert_eq!(v[0].why, Why::Found { at: NOW - DAY });
}

#[tokio::test]
async fn gather_reads_a_lists_titles_with_what_the_views_need() {
    use sinephile_persistence::repositories::{
        AvailabilityRepository, DownloadRepository, DownloadState, ListRef, ListRepository,
        MediaRepository, NewDownload, PlayableRepository, ProfileRepository,
    };
    use sinephile_persistence::{Db, NewMediaItem};
    use sinephile_taste::views::gather;
    use std::collections::HashMap;

    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let film = |t: &str, y: i64, m: Option<i64>| NewMediaItem {
        runtime_minutes: m,
        ..NewMediaItem::film(t, y)
    };
    let a = media
        .insert(&film("Sunrise", 1927, Some(94)))
        .await
        .unwrap();
    let b = media.insert(&film("Tabu", 1931, Some(86))).await.unwrap();
    let c = media.insert(&film("City Girl", 1930, None)).await.unwrap();
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    for id in [a, b, c] {
        ProfileRepository::new(&db)
            .add_to_watchlist(me, id, None)
            .await
            .unwrap();
    }
    // Newest at the top: c, b, a. Then a is given top priority.
    ListRepository::new(&db)
        .set_entry(me, ListRef::Watchlist, a, 3, None)
        .await
        .unwrap();
    PlayableRepository::new(&db)
        .replace(&[b], "2026-12-25T10:00:00Z")
        .await
        .unwrap();
    let downloads = DownloadRepository::new(&db);
    let d = downloads
        .add(&NewDownload {
            media_item_id: Some(c),
            title: "City Girl",
            source: "a test download",
            torrent: None,
            backend: "librqbit",
            priority: 0,
            limit_kib: None,
            not_before: None,
            reason: None,
            file_index: None,
        })
        .await
        .unwrap();
    downloads.finish(d, "D:/Films/City Girl.mkv").await.unwrap();
    assert_eq!(
        downloads.get(d).await.unwrap().unwrap().state,
        DownloadState::Done
    );
    let answers = AvailabilityRepository::new(&db);
    answers.record(a, 0, "2026-12-20T10:00:00Z").await.unwrap();
    answers.record(a, 2, "2026-12-24T10:00:00Z").await.unwrap();

    let facts = gather(&db, me, ListRef::Watchlist, &HashMap::from([(a, 0.7_f32)]))
        .await
        .unwrap();
    let ids: Vec<i64> = facts.iter().map(|f| f.id).collect();
    assert_eq!(ids, vec![c, b, a]);
    let (fc, fb, fa) = (&facts[0], &facts[1], &facts[2]);
    assert!(fc.downloaded && !fc.playable_now && fc.runtime_minutes.is_none());
    assert!(fb.playable_now && fb.runtime_minutes == Some(86) && fb.availability.is_none());
    assert_eq!((fa.place, fa.priority, fa.closeness), (2, 3, Some(0.7)));
    let got = fa.availability.unwrap();
    assert_eq!(got.streams, 2);
    assert_eq!(got.became_at, Some(1_798_106_400)); // 2026-12-24T10:00:00Z, found after none
    assert_eq!(got.checked_at, 1_798_106_400);
}
