//! Playable now (Appendix F, I41): the Archive's most watched feature films, matched to the catalogue, and asked again
//! only weekly and only while the built-in source is on.

use sinephile_metadata_api::{FakeTransport, Response};
use sinephile_persistence::model::NewMediaItem;
use sinephile_persistence::repositories::{MediaRepository, PlayableRepository, SourceRepository};
use sinephile_persistence::Db;
use sinephile_sources::backends::archive;
use sinephile_sources::playable::{at_launch, Report};

/// What the Archive's search answers: its docs, most downloaded first (ids are the Archive's own form).
fn search(docs: &[(&str, &str, Option<&str>)]) -> Response {
    let docs: Vec<String> = docs
        .iter()
        .map(|(id, title, year)| match year {
            Some(y) => format!(r#"{{"identifier":"{id}","title":"{title}","year":"{y}"}}"#),
            None => format!(r#"{{"identifier":"{id}","title":"{title}"}}"#),
        })
        .collect();
    Response::new(
        200,
        format!(r#"{{"response":{{"docs":[{}]}}}}"#, docs.join(",")),
    )
}

#[tokio::test]
async fn the_archives_most_watched_are_matched_to_the_catalogue_weekly_while_the_source_is_on() {
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let nosferatu = media
        .insert(&NewMediaItem::film("Nosferatu", 1922))
        .await
        .unwrap();
    let remake = media
        .insert(&NewMediaItem::film("Nosferatu", 1979))
        .await
        .unwrap();
    let night = media
        .insert(&NewMediaItem::film("Night of the Living Dead", 1968))
        .await
        .unwrap();
    let _ = remake;

    let http = FakeTransport::new();
    http.push(search(&[
        // The year in the title: the 1922 film, not the 1979 one.
        ("Nosferatu_1922", "Nosferatu (1922)", None),
        // The year in its own field, one off the catalogue's (a premiere and a release).
        (
            "night_of_the_living_dead",
            "Night of the Living Dead",
            Some("1969"),
        ),
        // Not in the catalogue: left out.
        ("some_home_movie", "A Home Movie", Some("1950")),
        // A title two films share, and no year: which one is unknown, so neither.
        ("nosferatu_unknown", "Nosferatu", None),
    ]));
    let now = 1_798_192_800; // 2026-12-25T10:00:00Z
    let report = at_launch(&db, &http, now).await.unwrap();
    assert_eq!(
        report,
        Report::Refreshed {
            listed: 4,
            matched: 2
        }
    );
    assert_eq!(
        PlayableRepository::new(&db).list(10).await.unwrap(),
        vec![nosferatu, night]
    );
    assert_eq!(
        PlayableRepository::new(&db)
            .fetched_at()
            .await
            .unwrap()
            .as_deref(),
        Some("2026-12-25T10:00:00Z")
    );
    let asked = http.requests.lock().unwrap()[0].url.clone();
    assert!(
        asked.contains("feature_films") && asked.contains("downloads+desc"),
        "{asked}"
    );

    // Within the week: nothing asked.
    assert_eq!(
        at_launch(&db, &http, now + 6 * 86_400).await.unwrap(),
        Report::Fresh
    );
    assert_eq!(http.request_count(), 1);

    // With the source switched off: nothing asked, even a week on.
    let sources = SourceRepository::new(&db);
    sources.ensure(&[archive::ID]).await.unwrap();
    sources.set_enabled(archive::ID, false).await.unwrap();
    assert_eq!(
        at_launch(&db, &http, now + 8 * 86_400).await.unwrap(),
        Report::Off
    );
    assert_eq!(http.request_count(), 1);
}
