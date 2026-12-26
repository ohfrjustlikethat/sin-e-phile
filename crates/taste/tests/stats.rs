//! Watch stats (Phase 20, ADR-0043) and what is on this PC (Appendix F, I32).

use std::collections::HashMap;

use sinephile_persistence::repositories::Viewing;
use sinephile_taste::stats::{compute, read, resolution, shelves, Known};

fn seen(id: i64, at: &str, secs: i64, completed: bool) -> Viewing {
    Viewing {
        media_item_id: id,
        started_at: at.into(),
        watched_seconds: secs,
        completed,
        stopped_at_seconds: None,
    }
}

fn film(title: &str, year: i64, director: (i64, &str), genres: &[&str], country: &str) -> Known {
    Known {
        title: title.into(),
        year: Some(year),
        directors: vec![(director.0, director.1.into())],
        genres: genres.iter().map(|g| g.to_string()).collect(),
        countries: vec![country.into()],
        is_film: true,
    }
}

#[test]
fn hours_films_directors_returned_to_and_decades() {
    let known: HashMap<i64, Known> = [
        (
            1,
            film(
                "Tokyo Story",
                1953,
                (10, "Yasujirō Ozu"),
                &["Drama"],
                "Japan",
            ),
        ),
        (
            2,
            film(
                "Late Spring",
                1949,
                (10, "Yasujirō Ozu"),
                &["Drama"],
                "Japan",
            ),
        ),
        (
            3,
            film(
                "Sunrise",
                1927,
                (11, "F. W. Murnau"),
                &["Drama", "Romance"],
                "United States",
            ),
        ),
        (
            4,
            Known {
                title: "Episode".into(),
                year: Some(2019),
                is_film: false,
                ..Default::default()
            },
        ),
        (
            5,
            film(
                "Tabu",
                1931,
                (11, "F. W. Murnau"),
                &["Drama"],
                "United States",
            ),
        ),
    ]
    .into_iter()
    .collect();
    let viewings = vec![
        seen(1, "2026-01-05 20:00:00", 8_160, true),
        seen(1, "2026-03-01 20:00:00", 8_160, true), // a rewatch: one film
        seen(2, "2025-11-11 20:00:00", 6_480, true),
        seen(3, "2026-02-14 20:00:00", 5_640, true),
        seen(4, "2026-02-15 20:00:00", 3_000, true),
        seen(5, "2026-04-01 20:00:00", 900, false), // given up: its time counts, not as a film
    ];
    let s = compute(&viewings, &[], &known, 2026);
    assert!(
        (s.hours - (8_160.0 * 2.0 + 6_480.0 + 5_640.0 + 3_000.0 + 900.0) / 3_600.0).abs() < 1e-9
    );
    assert_eq!((s.films, s.episodes), (3, 1));
    // Ozu twice; Murnau once watched (Tabu was given up), so not "returned to".
    assert_eq!(s.directors.len(), 1);
    assert_eq!(
        (s.directors[0].name.as_str(), s.directors[0].films),
        ("Yasujirō Ozu", 2)
    );
    assert_eq!(s.decades, vec![(1920, 1), (1940, 1), (1950, 1), (2010, 1)]);
}

#[test]
fn a_year_in_film_counts_its_own_months_its_first_times_and_its_best() {
    let known: HashMap<i64, Known> = [
        (
            1,
            film(
                "Tokyo Story",
                1953,
                (10, "Yasujirō Ozu"),
                &["Drama"],
                "Japan",
            ),
        ),
        (
            2,
            film(
                "Late Spring",
                1949,
                (10, "Yasujirō Ozu"),
                &["Drama"],
                "Japan",
            ),
        ),
        (
            3,
            film(
                "Sunrise",
                1927,
                (11, "F. W. Murnau"),
                &["Romance"],
                "United States",
            ),
        ),
    ]
    .into_iter()
    .collect();
    let viewings = vec![
        seen(1, "2025-06-01 20:00:00", 8_160, true), // first seen last year
        seen(1, "2026-01-05 20:00:00", 8_160, true),
        seen(2, "2026-01-20 20:00:00", 6_480, true),
        seen(3, "2026-12-24 20:00:00", 5_640, true),
    ];
    let ratings = vec![
        (1, 8, "2025-06-02T10:00:00Z".to_string()), // rated last year: not this year's best
        (2, 9, "2026-01-21T10:00:00Z".to_string()),
        (3, 10, "2026-12-25T10:00:00Z".to_string()),
    ];
    let y = compute(&viewings, &ratings, &known, 2026).year;
    assert_eq!((y.films, y.first_time), (3, 2));
    assert_eq!(y.by_month, [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    assert!((y.hours - (8_160.0 + 6_480.0 + 5_640.0) / 3_600.0).abs() < 1e-9);
    assert_eq!(y.best, vec![(3, 10), (2, 9)]);
    assert_eq!(y.oldest, Some((3, 1927)));
    assert_eq!(y.top_genre.as_deref(), Some("Drama"));
    assert_eq!(y.top_country.as_deref(), Some("Japan"));
}

#[test]
fn files_on_this_pc_by_resolution_and_codec() {
    assert_eq!(resolution(Some(2160)), "4K");
    assert_eq!(resolution(Some(1080)), "1080p");
    assert_eq!(resolution(Some(800)), "720p");
    assert_eq!(resolution(Some(576)), "SD");
    assert_eq!(resolution(None), "Not read yet");
    let rows = vec![
        (Some(1080), Some("HEVC".to_string()), 4_000, Some(6_000)),
        (Some(1080), Some("hevc".to_string()), 3_000, Some(5_400)),
        (Some(2160), Some("hevc".to_string()), 20_000, Some(7_200)),
        (None, None, 700, None),
    ];
    let s = shelves(&rows);
    assert_eq!(
        (s[0].resolution.as_str(), s[0].files, s[0].bytes),
        ("4K", 1, 20_000)
    );
    assert_eq!(
        (
            s[1].resolution.as_str(),
            s[1].codec.as_str(),
            s[1].files,
            s[1].seconds
        ),
        ("1080p", "hevc", 2, 11_400)
    );
    assert_eq!(
        (s[2].resolution.as_str(), s[2].codec.as_str()),
        ("Not read yet", "unknown")
    );
}

#[test]
fn what_was_read_is_counted_by_works_and_by_their_parts() {
    let sat = |part, at: &str, seconds, completed| Viewing {
        media_item_id: part,
        started_at: at.into(),
        watched_seconds: seconds,
        completed,
        stopped_at_seconds: None,
    };
    // Works 1 and 2 are one person's, and 3 another's; parts are ten times a work's number and on.
    let sittings = [
        sat(11, "2025-12-30 10:00:00", 1_800, true),
        sat(11, "2026-01-02 10:00:00", 1_800, true),
        sat(12, "2026-01-03 10:00:00", 1_800, true),
        sat(21, "2026-01-04 10:00:00", 900, true),
        sat(31, "2026-01-05 10:00:00", 900, false),
    ];
    let of = [(11, 1), (12, 1), (21, 2), (31, 3)].into();
    let by = |name: &str| vec![name.to_owned()];
    let makers = [(1, by("Hana Mori")), (2, by("Hana Mori")), (3, by("Ada"))].into();
    let r = read(&sittings, &of, &makers, 2026);
    assert_eq!((r.works, r.parts, r.year_parts), (2, 3, 3));
    assert!((r.hours - 2.0).abs() < 1e-9);
    assert_eq!(r.makers, [("Hana Mori".to_owned(), 2)]);
    assert_eq!(read(&sittings, &of, &makers, 2025).year_parts, 1);
}
