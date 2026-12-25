//! Lists (Phase 20, 20.1, migration 0038): what the migration does to a watchlist saved before it.

use sinephile_persistence::repositories::{
    ListRef, ListRepository, MediaRepository, ProfileRepository,
};
use sinephile_persistence::{Db, NewMediaItem};

#[tokio::test]
async fn a_watchlist_saved_before_lists_keeps_its_newest_first_order() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("lists.db");
    let db = Db::open(&path).await.expect("open");
    let media = MediaRepository::new(&db);
    let a = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let b = media
        .insert(&NewMediaItem::film("L'Atalante", 1934))
        .await
        .unwrap();
    let c = media
        .insert(&NewMediaItem::film("Ordet", 1955))
        .await
        .unwrap();
    let me = ProfileRepository::new(&db)
        .create("Ada", true)
        .await
        .unwrap();

    // Back to the schema before lists, and a watchlist saved the way it was then: dated, no order.
    db.migrate_down_to(37).await.expect("down to 37");
    for (id, when) in [
        (b, "2026-01-01 10:00:00"),
        (a, "2026-03-01 10:00:00"),
        (c, "2026-02-01 10:00:00"),
    ] {
        sqlx::query(
            "INSERT INTO watchlist_items (profile_id, media_item_id, added_at) VALUES (?, ?, ?)",
        )
        .bind(me)
        .bind(id)
        .bind(when)
        .execute(db.pool())
        .await
        .unwrap();
    }
    drop(db);

    // Opening again runs 0038: the order is the one the page showed, newest first.
    let db = Db::open(&path).await.expect("reopen");
    let order: Vec<i64> = ListRepository::new(&db)
        .entries(me, ListRef::Watchlist)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.media_item_id)
        .collect();
    assert_eq!(order, vec![a, c, b]);

    // And what is saved next goes on top of it.
    let d = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Close-Up", 1990))
        .await
        .unwrap();
    ProfileRepository::new(&db)
        .add_to_watchlist(me, d, None)
        .await
        .unwrap();
    assert_eq!(
        ProfileRepository::new(&db).watchlist(me).await.unwrap(),
        vec![d, a, c, b]
    );
}
