//! What is read, kept the same here and on AniList (Phase 26, ADR-0067; docs/specs/sync.md, section 6): how far in each
//! work, its rating, and what is waiting to be read.
//!
//! AniList keeps one line a work, not one a sitting: a number of chapters, one of volumes, a state and a score. So the
//! nine rules made for Trakt become fewer. The furthest place wins and is never taken back; a score is the newer of the
//! two; nothing is sent about what somebody finished or gave up there. The whole list is one or two requests, so it is
//! read whole each time and nothing has to be queued: a write that did not go is found missing the next time.
//!
//! AniList's terms forbid gathering its data. This asks for the person's own list, and for the works they have here, and
//! for nothing else.

pub mod api;
mod run;
pub mod settle;

pub use api::ListError;
pub use run::{sync, Report};

use sinephile_persistence::repositories::CredentialRepository;
use sinephile_persistence::Db;

/// The service's name in the sync tables.
pub const SERVICE: &str = "anilist";
/// The profile setting holding the number of the person's own AniList app (public; it names their app).
pub const CLIENT_ID: &str = "anilist.client_id";
/// The profile secret holding their token, good for a year.
pub const TOKEN: &str = "anilist.token";
/// Who they are there.
pub const NAME: &str = "anilist.name";
/// Where AniList shows the token to be copied: what the person's app is told to come back to.
pub const COMES_BACK_TO: &str = "https://anilist.co/api/v2/oauth/pin";

/// The person's own app, by its number.
pub async fn client_id(db: &Db, profile: i64) -> Result<Option<String>, ListError> {
    Ok(CredentialRepository::new(db)
        .get(profile, CLIENT_ID)
        .await?
        .filter(|id| !id.is_empty()))
}

/// Keep the number of the person's app. AniList's are numbers, and a page's address may be pasted with it.
pub async fn set_client_id(db: &Db, profile: i64, id: &str) -> Result<(), ListError> {
    let id = id.trim();
    if !id.is_empty() && !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ListError::Pasted(
            "The client ID is the number beside your app's name on AniList.",
        ));
    }
    Ok(CredentialRepository::new(db)
        .set(profile, CLIENT_ID, id)
        .await?)
}

/// The page where they say yes, and are shown the token.
pub fn sign_in_at(client_id: &str) -> String {
    format!("https://anilist.co/api/v2/oauth/authorize?client_id={client_id}&response_type=token")
}

pub async fn token(db: &Db, profile: i64) -> Result<Option<String>, ListError> {
    Ok(CredentialRepository::new(db)
        .secret(profile, TOKEN)
        .await?
        .filter(|t| !t.is_empty()))
}

/// The token in what was pasted: by itself, or in the address of the page it was on.
pub fn token_in(pasted: &str) -> Option<&str> {
    let text = pasted.trim().trim_matches('"');
    let text = match text.split_once("access_token=") {
        Some((_, rest)) => rest.split(['&', '#']).next().unwrap_or(rest),
        None => text,
    };
    let parts: Vec<&str> = text.split('.').collect();
    let fits = |p: &&str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
    };
    (parts.len() == 3 && parts.iter().all(fits)).then_some(text)
}

/// Sign in with a pasted token: AniList is asked whose it is before it is kept. Returns their name there.
pub async fn sign_in(
    db: &Db,
    http: &dyn sinephile_metadata_api::Transport,
    profile: i64,
    pasted: &str,
) -> Result<String, ListError> {
    let token = token_in(pasted).ok_or(ListError::Pasted(
        "That is not AniList's token: copy all of what its page shows.",
    ))?;
    let who = api::Client::new(http, token).viewer().await?;
    let keep = CredentialRepository::new(db);
    keep.set_secret(profile, TOKEN, token).await?;
    keep.set(profile, NAME, &who.name).await?;
    Ok(who.name)
}

/// Forget the token. AniList has no way to be told: the person can take the access back in its settings.
pub async fn sign_out(db: &Db, profile: i64) -> Result<(), ListError> {
    let keep = CredentialRepository::new(db);
    keep.clear_secret(profile, TOKEN).await?;
    Ok(keep.set(profile, NAME, "").await?)
}

#[cfg(test)]
mod tests {
    use super::token_in;

    #[test]
    fn a_token_is_found_in_what_was_pasted() {
        assert_eq!(token_in(" aa.b-b.c_c \n"), Some("aa.b-b.c_c"));
        let page =
            "https://tv.example/pin#access_token=aa.bb.cc&token_type=Bearer&expires_in=31536000";
        assert_eq!(token_in(page), Some("aa.bb.cc"));
        for no in [
            "",
            "12345",
            "aa.bb",
            "aa.bb.cc.dd",
            "aa..cc",
            "a a.bb.cc",
            "https://tv.example/a.b.c",
        ] {
            assert_eq!(token_in(no), None, "{no}");
        }
    }
}
