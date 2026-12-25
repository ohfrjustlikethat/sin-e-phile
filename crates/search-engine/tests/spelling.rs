//! Appendix F, I36: a misspelt title finds the film, through the whole engine and a real (in-memory) catalogue.

use sinephile_persistence::repositories::{MediaRepository, SearchRepository};
use sinephile_persistence::{Db, MediaKind, NewMediaItem};
use sinephile_search_engine::{spell, Engine};

fn normalised(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

async fn add(db: &Db, title: &str, votes: i64) -> i64 {
    let id = MediaRepository::new(db)
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Film),
            primary_title: title.to_string(),
            release_year: Some(1954),
            rating_votes: Some(votes),
            ..Default::default()
        })
        .await
        .expect("insert");
    sqlx::query("UPDATE titles SET normalised = ? WHERE media_item_id = ?")
        .bind(normalised(title))
        .bind(id)
        .execute(db.pool())
        .await
        .expect("normalise");
    SearchRepository::new(db)
        .index_item(id, title, "", "", "")
        .await
        .expect("index");
    id
}

/// A catalogue where "samurai", "story", "fireflies", "fire" and "flies" are well known words (in more than
/// `spell::UNCOMMON_UP_TO` titles), and one stray title misspells "samuri".
async fn catalogue() -> (Db, i64, i64) {
    let db = Db::in_memory().await.expect("database");
    let seven = add(&db, "Seven Samurai", 350_000).await;
    let grave = add(&db, "Grave of the Fireflies", 300_000).await;
    for i in 0..=spell::UNCOMMON_UP_TO {
        add(&db, &format!("Samurai Story {i}"), 100).await;
        add(&db, &format!("Fireflies at Night {i}"), 100).await;
        add(&db, &format!("Fire and Flies {i}"), 100).await;
    }
    add(&db, "Samuri Nights", 5).await;
    (db, seven, grave)
}

#[tokio::test]
async fn a_misspelt_title_finds_the_film_first() {
    let (db, seven, grave) = catalogue().await;
    let mut engine = Engine::keyword_only();
    assert!(!engine.has_spelling(), "read on demand, or by the warm-up");

    let hits = engine
        .search(&db, "Seven Samuri", 10)
        .await
        .expect("search");
    assert_eq!(
        hits.first().map(|h| h.media_item_id),
        Some(seven),
        "{hits:?}"
    );
    assert!(
        engine.has_spelling(),
        "the first misspelling read the words"
    );

    let hits = engine
        .search(&db, "Grave of the Fireflys", 10)
        .await
        .expect("search");
    assert_eq!(
        hits.first().map(|h| h.media_item_id),
        Some(grave),
        "{hits:?}"
    );

    let hits = engine
        .search(&db, "Grave of the Fire Flies", 10)
        .await
        .expect("search");
    assert_eq!(
        hits.first().map(|h| h.media_item_id),
        Some(grave),
        "two words joined"
    );
}

#[tokio::test]
async fn known_words_are_not_respelt_and_the_words_are_not_read_for_them() {
    let (db, _, _) = catalogue().await;
    let mut engine = Engine::keyword_only();
    let hits = engine
        .search(&db, "samurai story", 10)
        .await
        .expect("search");
    assert!(!hits.is_empty());
    assert!(
        !engine.has_spelling(),
        "every word well known: nothing to correct, nothing read"
    );
}
