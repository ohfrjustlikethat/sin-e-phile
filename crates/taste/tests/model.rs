//! Phase 15: abandoning early and late mean different things (E2), and a taste that changes
//! over time is followed (E4), from the database rows through the model.

use sinephile_persistence::model::{Form, NewMediaItem};
use sinephile_persistence::repositories::{
    MediaRepository, NewWork, Numbers, ProfileRepository, WorkRepository,
};
use sinephile_persistence::Db;
use sinephile_taste::axes::axes;
use sinephile_taste::model::signals;
use sinephile_taste::modes::{modes, weigh, Signal};
use sinephile_taste::Statements;

async fn film(db: &Db, title: &str, genre: &str) -> i64 {
    let id = MediaRepository::new(db)
        .insert(&NewMediaItem {
            runtime_minutes: Some(100),
            ..NewMediaItem::film(title, 1980)
        })
        .await
        .unwrap();
    sqlx::query("INSERT INTO genres (name) VALUES (?) ON CONFLICT DO NOTHING")
        .bind(genre)
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO media_genres (media_item_id, genre_id) SELECT ?, id FROM genres WHERE name = ?")
        .bind(id)
        .bind(genre)
        .execute(db.pool())
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn abandoning_at_five_minutes_and_at_eighty_mean_different_things() {
    let db = Db::in_memory().await.unwrap();
    let early = film(&db, "Walked Out Of", "Horror").await;
    let late = film(&db, "Nearly Finished", "Drama").await;
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    let profiles = ProfileRepository::new(&db);
    profiles
        .record_viewing(me, early, 300, false, 300)
        .await
        .unwrap();
    profiles
        .record_viewing(me, late, 4_800, false, 4_800)
        .await
        .unwrap();

    let w = weigh(&signals(&db, me, 20_764.0).await.unwrap());
    let of = |id| w.iter().find(|(i, _)| *i == id).unwrap().1;
    assert!(
        of(early) < -0.5,
        "five minutes in: not for me ({})",
        of(early)
    );
    assert!(
        of(late) > -0.25 && of(late) < 0.0,
        "eighty minutes in: barely a negative ({})",
        of(late)
    );

    // And it shows in the axes: what was walked out of early is what it turns away from.
    let a = axes(&db, &w, &Statements::default()).await.unwrap();
    assert_eq!(a.avoids[0].0, "Horror", "{:?}", a.avoids);
}

#[test]
fn a_taste_that_moves_is_followed_and_the_old_one_fades() {
    // Twelve horror films loved two years ago; twelve documentaries loved last month.
    let horror = |i: usize| (i as i64, vec![1.0, 0.01 * i as f32, 0.0]);
    let docs = |i: usize| (100 + i as i64, vec![0.0, 0.01 * i as f32, 1.0]);
    let run = |horror_age: f64, docs_age: f64| {
        let mut signals = Vec::new();
        for i in 0..12 {
            signals.push((horror(i).0, Signal::Completed, horror_age));
            signals.push((docs(i).0, Signal::Completed, docs_age));
        }
        let w = weigh(&signals);
        let liked: Vec<(i64, Vec<f32>, f64)> = w
            .iter()
            .map(|(id, weight)| {
                let v = if *id < 100 {
                    horror(*id as usize).1
                } else {
                    docs((*id - 100) as usize).1
                };
                (*id, v, *weight)
            })
            .collect();
        modes(&liked)
    };
    let now = run(730.0, 30.0);
    assert!(
        now[0].members.iter().all(|id| *id >= 100),
        "the strongest mode is the recent taste"
    );
    assert!(
        now[0].weight > 0.7,
        "and the old one has faded to a small share: {}",
        now[0].weight
    );
    // The other way round: the model follows time, not the genre.
    let then = run(30.0, 730.0);
    assert!(then[0].members.iter().all(|id| *id < 100));
}

/// A show, or a series of books, is followed once three of its parts are finished, or all it has: until then it is met.
#[tokio::test]
async fn parts_finished_say_something_of_the_whole() {
    let db = Db::in_memory().await.unwrap();
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    let profiles = ProfileRepository::new(&db);
    let works = WorkRepository::new(&db);
    let of = |title: &str, form| NewWork {
        form,
        title: title.into(),
        names: vec![],
        makers: vec![],
        genres: vec![],
        audience: None,
        year: None,
        ended: None,
        volumes: None,
        language: None,
        known: None,
        anilist: None,
        article: None,
        synopsis: None,
        adult: false,
    };
    let ids = works
        .add(&[
            of("Harbour Lights", Form::Manga),
            of("Night Ferry", Form::Manga),
            of("The Lamp", Form::Book),
            of("The Coast", Form::Book),
        ])
        .await
        .unwrap();
    let mut parts = Vec::new();
    for (work, count) in ids.iter().zip([5, 5, 1, 1]) {
        let mut of = Vec::new();
        for n in 1..=count {
            let numbers = Numbers {
                volume: Some(f64::from(n)),
                chapter: None,
            };
            of.push(works.part(*work, numbers, "A volume").await.unwrap());
        }
        parts.push(of);
    }
    // Three volumes, one of them twice; two volumes; a whole novel; a novel put down.
    for part in parts[0][..3].iter().chain(&parts[0][..1]) {
        profiles
            .record_viewing(me, *part, 3_600, true, 200)
            .await
            .unwrap();
    }
    for part in &parts[1][..2] {
        profiles
            .record_viewing(me, *part, 3_600, true, 200)
            .await
            .unwrap();
    }
    profiles
        .record_viewing(me, parts[2][0], 3_600, true, 200)
        .await
        .unwrap();
    profiles
        .record_viewing(me, parts[3][0], 60, false, 2)
        .await
        .unwrap();
    let mut said = signals(&db, me, 1e9).await.unwrap();
    said.sort_by_key(|s| s.0);
    let said: Vec<(i64, Signal)> = said.into_iter().map(|(id, s, _)| (id, s)).collect();
    assert_eq!(
        said,
        [
            (ids[0], Signal::Completed),
            (ids[1], Signal::AlreadySeen),
            (ids[2], Signal::Completed),
            (ids[3], Signal::AlreadySeen),
        ]
    );
}
