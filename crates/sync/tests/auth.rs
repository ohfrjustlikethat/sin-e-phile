//! Signing in to Trakt with the person's own app (ADR-0059): the device flow, and tokens refreshed in one write.

use sinephile_metadata_api::{FakeTransport, Response};
use sinephile_persistence::repositories::{CredentialRepository, ProfileRepository};
use sinephile_persistence::Db;
use sinephile_sync::auth::{self, Poll, Tokens, CLIENT_ID};
use sinephile_sync::TraktError;

const NOW: i64 = 1_798_192_800;

#[tokio::test]
async fn the_device_flow_gives_a_code_then_waits_then_signs_in() {
    let http = FakeTransport::new();
    http.push(Response::new(200, r#"{"device_code":"d","user_code":"5A7B3C","verification_url":"https://trakt.tv/activate","expires_in":600,"interval":5}"#));
    let code = auth::device_code(&http, "cid").await.unwrap();
    assert_eq!((code.user_code.as_str(), code.interval), ("5A7B3C", 5));
    let asked = http.last_request().unwrap();
    assert!(asked.url.ends_with("/oauth/device/code"));
    assert!(asked.body.unwrap().contains("\"client_id\":\"cid\""));
    assert!(!asked.url.contains("secret"), "no client secret, ever");

    // Each answer while waiting, in turn (the fake answers last-queued first).
    let http = FakeTransport::new();
    http.push(Response::new(
        200,
        r#"{"access_token":"a","refresh_token":"r","expires_in":604800,"created_at":1798192800}"#,
    ));
    http.push(Response::new(418, ""));
    http.push(Response::new(429, ""));
    http.push(Response::new(410, ""));
    http.push(Response::new(400, ""));
    assert_eq!(auth::poll(&http, "cid", "d").await.unwrap(), Poll::Pending);
    assert_eq!(auth::poll(&http, "cid", "d").await.unwrap(), Poll::Expired);
    assert_eq!(auth::poll(&http, "cid", "d").await.unwrap(), Poll::SlowDown);
    assert_eq!(auth::poll(&http, "cid", "d").await.unwrap(), Poll::Denied);
    assert_eq!(
        auth::poll(&http, "cid", "d").await.unwrap(),
        Poll::Token(Tokens {
            access_token: "a".into(),
            refresh_token: "r".into(),
            expires_at: NOW + 604_800
        })
    );
}

#[tokio::test]
async fn a_token_near_its_end_is_refreshed_and_both_kept_and_a_refused_refresh_signs_out() {
    let db = Db::in_memory().await.unwrap();
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    CredentialRepository::new(&db)
        .set(me, CLIENT_ID, "cid")
        .await
        .unwrap();
    auth::save(
        &db,
        me,
        &Tokens {
            access_token: "old".into(),
            refresh_token: "r1".into(),
            expires_at: NOW + 3_600,
        },
    )
    .await
    .unwrap();

    let http = FakeTransport::new();
    http.push(Response::new(200, r#"{"access_token":"new","refresh_token":"r2","expires_in":604800,"created_at":1798192800}"#));
    let (cid, access) = auth::current(&db, &http, me, NOW).await.unwrap();
    assert_eq!((cid.as_str(), access.as_str()), ("cid", "new"));
    let kept = auth::load(&db, me).await.unwrap().unwrap();
    assert_eq!(
        (kept.access_token.as_str(), kept.refresh_token.as_str()),
        ("new", "r2"),
        "both, in one write"
    );
    assert!(http
        .last_request()
        .unwrap()
        .body
        .unwrap()
        .contains("\"refresh_token\":\"r1\""));

    // With days left, nothing is asked.
    let quiet = FakeTransport::new();
    assert_eq!(auth::current(&db, &quiet, me, NOW).await.unwrap().1, "new");
    assert_eq!(quiet.request_count(), 0);

    // Refused: signed out here too, and said.
    auth::save(
        &db,
        me,
        &Tokens {
            access_token: "x".into(),
            refresh_token: "spent".into(),
            expires_at: NOW,
        },
    )
    .await
    .unwrap();
    let http = FakeTransport::new();
    http.push(Response::new(
        400,
        r#"{"error":"invalid_grant","error_description":"session not found"}"#,
    ));
    assert_eq!(
        auth::current(&db, &http, me, NOW).await,
        Err(TraktError::SignedOut)
    );
    assert!(auth::load(&db, me).await.unwrap().is_none());
}
