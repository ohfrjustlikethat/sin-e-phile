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
fn a_mood_takes_what_is_as_close_as_its_cut_within_its_length() {
    let list = vec![
        Facts {
            closeness: Some(0.62),
            runtime_minutes: Some(95),
            ..title(1, 0)
        },
        Facts {
            closeness: Some(0.71),
            runtime_minutes: Some(130),
            ..title(2, 1)
        },
        Facts {
            closeness: Some(0.40),
            runtime_minutes: Some(90),
            ..title(3, 2)
        },
        Facts {
            closeness: None,
            runtime_minutes: Some(90),
            ..title(4, 3)
        },
        Facts {
            closeness: Some(0.66),
            runtime_minutes: None,
            ..title(5, 4)
        },
    ];
    assert_eq!(ids(&by_mood(&list, 0.55, None)), vec![2, 5, 1]);
    // "Tense, under 100 minutes": the length counts, and no runtime cannot be shown to fit.
    assert_eq!(ids(&by_mood(&list, 0.55, Some(100))), vec![1]);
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
