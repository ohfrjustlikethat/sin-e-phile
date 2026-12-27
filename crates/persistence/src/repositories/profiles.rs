//! Profiles, watch history, resume positions, watchlist, and settings.
//!
//! This is the data that cannot be rebuilt. The catalogue can be re-ingested from
//! public datasets; a user's viewing history exists nowhere else, which is why the
//! export in `crate::archive` covers exactly these tables.

use sqlx::Row;

use crate::db::{Db, DbError};

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub id: i64,
    pub name: String,
    pub is_default: bool,
    /// A design-system avatar colour name ("oxblood", "slate"…); `None` for the first.
    pub avatar_colour: Option<String>,
    /// Shows only what is positively known to suit children (Phase 14).
    pub is_kids: bool,
    /// The highest certification allowed when the profile has a TMDB key.
    pub kids_limit: Option<String>,
    pub last_used_at: Option<String>,
    /// A PIN is set (it lives wrapped in `profile_settings`, never here).
    pub has_pin: bool,
}

/// One viewing from the log, for the taste model (Phase 15).
#[derive(Debug, Clone, PartialEq)]
pub struct Viewing {
    pub media_item_id: i64,
    /// "YYYY-MM-DD HH:MM:SS" (UTC) or ISO, as recorded.
    pub started_at: String,
    pub watched_seconds: i64,
    pub completed: bool,
    /// Where it stopped, when known: the abandon point.
    pub stopped_at_seconds: Option<i64>,
}

/// What a new profile is made with.
#[derive(Debug, Clone, Default)]
pub struct NewProfile<'a> {
    pub name: &'a str,
    pub avatar_colour: Option<&'a str>,
    pub is_kids: bool,
    pub kids_limit: Option<&'a str>,
}

const PROFILE_COLUMNS: &str = "id, name, is_default, avatar_colour, is_kids, kids_limit, last_used_at,
    EXISTS (SELECT 1 FROM profile_settings s WHERE s.profile_id = profiles.id AND s.key = 'pin') AS has_pin";

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackPosition {
    pub media_item_id: i64,
    pub position_seconds: i64,
    pub duration_seconds: Option<i64>,
    pub audio_language: Option<String>,
    pub subtitle_language: Option<String>,
}

fn position_of(row: sqlx::sqlite::SqliteRow) -> Result<PlaybackPosition, DbError> {
    Ok(PlaybackPosition {
        media_item_id: row.try_get("media_item_id")?,
        position_seconds: row.try_get("position_seconds")?,
        duration_seconds: row.try_get("duration_seconds")?,
        audio_language: row.try_get("audio_language")?,
        subtitle_language: row.try_get("subtitle_language")?,
    })
}

/// What a mark as watched covers (Appendix F, I21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchScope {
    /// One film or one episode.
    Title(i64),
    /// One season of a series; `None` is its episodes without a season number.
    Season { series: i64, season: Option<i64> },
    /// Every episode of a series.
    Series(i64),
}

/// A show whose next episodes one profile keeps on this PC (Appendix F, I13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptShow {
    pub profile_id: i64,
    pub series_id: i64,
    pub episodes: i64,
    pub audio: Option<String>,
    pub quality: Option<String>,
}

pub struct ProfileRepository<'a> {
    db: &'a Db,
}

impl<'a> ProfileRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    pub async fn create(&self, name: &str, is_default: bool) -> Result<i64, DbError> {
        // A partial unique index makes two defaults impossible, so demote the
        // incumbent first rather than letting the insert fail. In one transaction: an
        // insert that fails (a name already taken) must not leave the demotion behind,
        // and no profile the default (round 10).
        let mut tx = self.db.write().await?;
        if is_default {
            sqlx::query("UPDATE profiles SET is_default = 0 WHERE is_default = 1")
                .execute(&mut *tx)
                .await?;
        }
        let id = sqlx::query_scalar(
            "INSERT INTO profiles (name, is_default) VALUES (?, ?) RETURNING id",
        )
        .bind(name)
        .bind(i64::from(is_default))
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    pub async fn default_profile(&self) -> Result<Option<Profile>, DbError> {
        let row = sqlx::query(crate::fixed(format!(
            "SELECT {PROFILE_COLUMNS} FROM profiles WHERE is_default = 1"
        )))
        .fetch_optional(self.db.pool())
        .await?;
        row.map(map_profile).transpose()
    }

    /// A profile with its avatar and kids settings; never the default (that stays with
    /// the first profile until the user says otherwise).
    pub async fn create_with(&self, p: &NewProfile<'_>) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO profiles (name, is_default, avatar_colour, is_kids, kids_limit)
             VALUES (?, 0, ?, ?, ?) RETURNING id",
        )
        .bind(p.name.trim())
        .bind(p.avatar_colour)
        .bind(i64::from(p.is_kids))
        .bind(p.kids_limit)
        .fetch_one(self.db.pool())
        .await?)
    }

    pub async fn get(&self, id: i64) -> Result<Option<Profile>, DbError> {
        let row = sqlx::query(crate::fixed(format!(
            "SELECT {PROFILE_COLUMNS} FROM profiles WHERE id = ?"
        )))
        .bind(id)
        .fetch_optional(self.db.pool())
        .await?;
        row.map(map_profile).transpose()
    }

    /// Name, avatar and kids settings in one write.
    pub async fn update(&self, id: i64, p: &NewProfile<'_>) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE profiles SET name = ?2, avatar_colour = ?3, is_kids = ?4, kids_limit = ?5
             WHERE id = ?1",
        )
        .bind(id)
        .bind(p.name.trim())
        .bind(p.avatar_colour)
        .bind(i64::from(p.is_kids))
        .bind(p.kids_limit)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// The one opened on launch when nobody is asked.
    pub async fn set_default(&self, id: i64) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query("UPDATE profiles SET is_default = 0 WHERE is_default = 1 AND id <> ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE profiles SET is_default = 1 WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Delete a profile and everything that is only its (the tables cascade). The last
    /// profile is never deleted; deleting the default hands it to the most recently used.
    /// Returns whether anything was deleted.
    pub async fn delete(&self, id: i64) -> Result<bool, DbError> {
        let mut tx = self.db.write().await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM profiles")
            .fetch_one(&mut *tx)
            .await?;
        let was_default: Option<i64> =
            sqlx::query_scalar("SELECT is_default FROM profiles WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(was_default) = was_default else {
            return Ok(false);
        };
        if count <= 1 {
            return Ok(false);
        }
        sqlx::query("DELETE FROM profiles WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if was_default == 1 {
            sqlx::query(
                "UPDATE profiles SET is_default = 1 WHERE id = (
                     SELECT id FROM profiles
                     ORDER BY last_used_at IS NULL, last_used_at DESC, id LIMIT 1)",
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Opened just now: the picker lists the most recent first.
    pub async fn touch(&self, id: i64) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE profiles SET last_used_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
        )
        .bind(id)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// The default profile's id, creating one if there is none. Profiles proper arrive
    /// in Phase 14; until then everything personal — resume points first — belongs to
    /// this one, and Phase 14's first real profile can adopt it.
    ///
    /// Safe to ask from many places at once, and it mends an install left without a
    /// default (round 10): two first asks at once each saw none; one made "You", the
    /// other demoted it and failed on the name, and every later launch failed the same
    /// way. Each step is now one statement, so asks at once cannot undo each other.
    pub async fn ensure_default(&self) -> Result<i64, DbError> {
        if let Some(p) = self.default_profile().await? {
            return Ok(p.id);
        }
        // Profiles but no default: the first profile has it back.
        sqlx::query(
            "UPDATE profiles SET is_default = 1
             WHERE id = (SELECT MIN(id) FROM profiles)
               AND NOT EXISTS (SELECT 1 FROM profiles WHERE is_default = 1)",
        )
        .execute(self.db.pool())
        .await?;
        // No profiles at all: "You", made once however many ask.
        sqlx::query(
            "INSERT OR IGNORE INTO profiles (name, is_default)
             SELECT 'You', 1 WHERE NOT EXISTS (SELECT 1 FROM profiles)",
        )
        .execute(self.db.pool())
        .await?;
        self.default_profile()
            .await?
            .map(|p| p.id)
            .ok_or(DbError::Sqlx(sqlx::Error::RowNotFound))
    }

    pub async fn all(&self) -> Result<Vec<Profile>, DbError> {
        let rows = sqlx::query(crate::fixed(format!(
            "SELECT {PROFILE_COLUMNS} FROM profiles
             ORDER BY last_used_at IS NULL, last_used_at DESC, id"
        )))
        .fetch_all(self.db.pool())
        .await?;
        rows.into_iter().map(map_profile).collect()
    }

    /// The profile's rating of a title in half stars (ADR-0056): `halves` 1 to 10 is 0.5 to 5
    /// stars. Rating again replaces it, `None` clears it.
    pub async fn rate(
        &self,
        profile_id: i64,
        media_item_id: i64,
        halves: Option<i64>,
    ) -> Result<(), DbError> {
        match halves {
            Some(halves) if (1..=10).contains(&halves) => {
                sqlx::query(
                    "INSERT INTO ratings (profile_id, media_item_id, halves) VALUES (?1, ?2, ?3)
                     ON CONFLICT (profile_id, media_item_id) DO UPDATE
                       SET halves = excluded.halves, rated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
                )
                .bind(profile_id)
                .bind(media_item_id)
                .bind(halves)
                .execute(self.db.pool())
                .await?;
            }
            Some(halves) => {
                return Err(DbError::Invalid(format!(
                    "{halves} is not 1 to 10 half stars"
                )))
            }
            None => {
                sqlx::query("DELETE FROM ratings WHERE profile_id = ?1 AND media_item_id = ?2")
                    .bind(profile_id)
                    .bind(media_item_id)
                    .execute(self.db.pool())
                    .await?;
            }
        }
        Ok(())
    }

    /// A rating given at `rated_at` (an import or a sync: the day it was given elsewhere), in half stars 1 to 10, and
    /// learnt by this app at `learnt_at` (the import's or the sync's own clock; migration 0042: what the taste model
    /// reads dates it by the later, and the same rating sent again keeps the day it was first learnt). It replaces a
    /// rating only if it is not older than the one held, so an old file never overwrites a newer rating.
    pub async fn rate_at(
        &self,
        profile_id: i64,
        media_item_id: i64,
        halves: i64,
        rated_at: &str,
        learnt_at: &str,
    ) -> Result<(), DbError> {
        if !(1..=10).contains(&halves) {
            return Err(DbError::Invalid(format!(
                "{halves} is not 1 to 10 half stars"
            )));
        }
        sqlx::query(
            "INSERT INTO ratings (profile_id, media_item_id, halves, rated_at, learnt_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (profile_id, media_item_id) DO UPDATE
               SET learnt_at = CASE WHEN excluded.halves = ratings.halves AND excluded.rated_at = ratings.rated_at
                                    THEN ratings.learnt_at ELSE excluded.learnt_at END,
                      halves = excluded.halves, rated_at = excluded.rated_at
               WHERE excluded.rated_at >= ratings.rated_at",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(halves)
        .bind(rated_at)
        .bind(learnt_at)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Every rating with its time exactly as stored: (title, half stars, rated_at), oldest first.
    pub async fn ratings_stored(
        &self,
        profile_id: i64,
    ) -> Result<Vec<(i64, i64, String)>, DbError> {
        Ok(sqlx::query_as(
            "SELECT media_item_id, halves, rated_at FROM ratings WHERE profile_id = ?1
             ORDER BY rated_at, media_item_id",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Each anime this profile watched any of (Phase 20: MyAnimeList's export): (the series or film, distinct episodes
    /// of it watched, the episodes the catalogue knows, whether the title itself was watched whole).
    pub async fn anime_watched(
        &self,
        profile_id: i64,
    ) -> Result<Vec<(i64, i64, i64, bool)>, DbError> {
        let rows: Vec<(i64, i64, i64, i64)> = sqlx::query_as(
            "WITH watched AS (SELECT DISTINCT media_item_id FROM watch_events WHERE profile_id = ?1 AND completed = 1),
                  eps AS (SELECT e.series_id AS id, COUNT(*) AS n FROM episodes e
                            JOIN watched w ON w.media_item_id = e.media_item_id GROUP BY e.series_id),
                  ids AS (SELECT id FROM eps UNION SELECT media_item_id FROM watched)
             SELECT m.id, COALESCE(eps.n, 0),
                    (SELECT COUNT(*) FROM episodes e WHERE e.series_id = m.id),
                    m.id IN (SELECT media_item_id FROM watched)
             FROM ids JOIN media_items m ON m.id = ids.id
             LEFT JOIN eps ON eps.id = m.id
             WHERE m.kind IN ('anime_series', 'anime_film')
             ORDER BY m.id",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, n, total, whole)| (id, n, total, whole != 0))
            .collect())
    }

    /// Remove one watch, the one that started at `started_at` (a sync: a watch removed on the other side). Whether
    /// there was one.
    pub async fn remove_watch_at(
        &self,
        profile_id: i64,
        media_item_id: i64,
        started_at: &str,
    ) -> Result<bool, DbError> {
        let gone = sqlx::query(
            "DELETE FROM watch_events WHERE profile_id = ? AND media_item_id = ? AND started_at = ?",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(started_at)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(gone > 0)
    }

    /// When a watch recorded by [`Self::record_viewing`] started, as stored (what a sync links it by).
    pub async fn watch_started_at(&self, watch_event_id: i64) -> Result<Option<String>, DbError> {
        Ok(
            sqlx::query_scalar("SELECT started_at FROM watch_events WHERE id = ?")
                .bind(watch_event_id)
                .fetch_optional(self.db.pool())
                .await?,
        )
    }

    /// Hide a title from this profile's history (Appendix F, I59): its watches, its place, and what was noticed of it
    /// (detail views, searches), for the title and, for a show, each of its episodes; so it leaves history, Continue
    /// watching and what recommendations stand on. Its rating and list places stay: those were said, not watched. How
    /// many watches went.
    pub async fn hide_from_history(
        &self,
        profile_id: i64,
        media_item_id: i64,
    ) -> Result<u64, DbError> {
        let mut tx = self.db.write().await?;
        let scope = "(SELECT ?2 UNION SELECT media_item_id FROM episodes WHERE series_id = ?2)";
        let gone = sqlx::query(crate::fixed(format!(
            "DELETE FROM watch_events WHERE profile_id = ?1 AND media_item_id IN {scope}"
        )))
        .bind(profile_id)
        .bind(media_item_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        for table in ["playback_positions", "signals"] {
            sqlx::query(crate::fixed(format!(
                "DELETE FROM {table} WHERE profile_id = ?1 AND media_item_id IN {scope}"
            )))
            .bind(profile_id)
            .bind(media_item_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(gone)
    }

    /// Follow a show, or stop (Appendix F, I47). Whether that changed anything.
    pub async fn follow(&self, profile_id: i64, series_id: i64, on: bool) -> Result<bool, DbError> {
        let q = if on {
            "INSERT INTO followed_shows (profile_id, series_id) VALUES (?, ?) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM followed_shows WHERE profile_id = ? AND series_id = ?"
        };
        let changed = sqlx::query(q)
            .bind(profile_id)
            .bind(series_id)
            .execute(self.db.pool())
            .await?
            .rows_affected();
        Ok(changed == 1)
    }

    /// Keep the next `episodes` of a show on this PC (Appendix F, I13), fetched in this sound and quality when they say;
    /// 0 is no longer. Keeping a show's next episodes follows it: what airs next is part of what is next.
    pub async fn keep_next(
        &self,
        profile_id: i64,
        series_id: i64,
        episodes: i64,
        audio: Option<&str>,
        quality: Option<&str>,
    ) -> Result<(), DbError> {
        if episodes > 0 {
            self.follow(profile_id, series_id, true).await?;
        }
        sqlx::query(
            "UPDATE followed_shows SET keep_next = ?3, keep_audio = ?4, keep_quality = ?5
              WHERE profile_id = ?1 AND series_id = ?2",
        )
        .bind(profile_id)
        .bind(series_id)
        .bind(episodes)
        .bind(audio)
        .bind(quality)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Every show whose next episodes are kept, by every profile.
    pub async fn kept_shows(&self) -> Result<Vec<KeptShow>, DbError> {
        let rows = sqlx::query(
            "SELECT profile_id, series_id, keep_next, keep_audio, keep_quality FROM followed_shows
              WHERE keep_next > 0 ORDER BY profile_id, series_id",
        )
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| KeptShow {
                profile_id: r.get(0),
                series_id: r.get(1),
                episodes: r.get(2),
                audio: r.get(3),
                quality: r.get(4),
            })
            .collect())
    }

    /// Whether this profile follows the show.
    pub async fn follows(&self, profile_id: i64, series_id: i64) -> Result<bool, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM followed_shows WHERE profile_id = ? AND series_id = ?)",
        )
        .bind(profile_id)
        .bind(series_id)
        .fetch_one(self.db.pool())
        .await?)
    }

    /// The title's own rating, in half stars.
    pub async fn rating(
        &self,
        profile_id: i64,
        media_item_id: i64,
    ) -> Result<Option<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT halves FROM ratings WHERE profile_id = ?1 AND media_item_id = ?2",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .fetch_optional(self.db.pool())
        .await?)
    }

    /// One season of a show, in half stars (ADR-0056: a show is rated season by season);
    /// rating again replaces it, `None` clears it.
    pub async fn rate_season(
        &self,
        profile_id: i64,
        series_id: i64,
        season: i64,
        halves: Option<i64>,
    ) -> Result<(), DbError> {
        match halves {
            Some(halves) if (1..=10).contains(&halves) => {
                sqlx::query(
                    "INSERT INTO season_ratings (profile_id, series_id, season, halves)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (profile_id, series_id, season) DO UPDATE
                       SET halves = excluded.halves, rated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
                )
                .bind(profile_id)
                .bind(series_id)
                .bind(season)
                .bind(halves)
                .execute(self.db.pool())
                .await?;
            }
            Some(halves) => {
                return Err(DbError::Invalid(format!(
                    "{halves} is not 1 to 10 half stars"
                )))
            }
            None => {
                sqlx::query(
                    "DELETE FROM season_ratings WHERE profile_id = ?1 AND series_id = ?2 AND season = ?3",
                )
                .bind(profile_id)
                .bind(series_id)
                .bind(season)
                .execute(self.db.pool())
                .await?;
            }
        }
        Ok(())
    }

    /// A show's rated seasons: (season, half stars), in season order.
    pub async fn season_ratings(
        &self,
        profile_id: i64,
        series_id: i64,
    ) -> Result<Vec<(i64, i64)>, DbError> {
        Ok(sqlx::query_as(
            "SELECT season, halves FROM season_ratings
             WHERE profile_id = ?1 AND series_id = ?2 ORDER BY season",
        )
        .bind(profile_id)
        .bind(series_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// The rating every reader of taste uses, in half stars: the title's own, or for a show
    /// with rated seasons, their average (the `title_ratings` view).
    pub async fn rating_of(
        &self,
        profile_id: i64,
        media_item_id: i64,
    ) -> Result<Option<f64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT halves FROM title_ratings WHERE profile_id = ?1 AND media_item_id = ?2",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .fetch_optional(self.db.pool())
        .await?)
    }

    /// How many films and shows the profile has rated (a show with rated seasons is one). Books are not counted: this
    /// is how far somebody is through the ratings Home asks for, which are of films.
    pub async fn rated_count(&self, profile_id: i64) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT COUNT(*) FROM title_ratings r JOIN media_items m ON m.id = r.media_item_id
              WHERE r.profile_id = ?1 AND m.kind NOT IN ('manga_chapter', 'comic_issue')",
        )
        .bind(profile_id)
        .fetch_one(self.db.pool())
        .await?)
    }

    /// Remove a film or a show from Continue watching (ADR-0056): hidden, its place kept,
    /// back once it is played again.
    pub async fn hide_from_continue(
        &self,
        profile_id: i64,
        media_item_id: i64,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO continue_hidden (profile_id, media_item_id) VALUES (?1, ?2)
             ON CONFLICT (profile_id, media_item_id) DO UPDATE SET hidden_at = datetime('now')",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// What is hidden from Continue watching now: removed, and not played since (no
    /// position of it, or of one of the show's episodes, saved after it was removed).
    pub async fn hidden_from_continue(&self, profile_id: i64) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT h.media_item_id FROM continue_hidden h
             WHERE h.profile_id = ?1
               AND NOT EXISTS (
                   SELECT 1 FROM playback_positions p
                   LEFT JOIN episodes e ON e.media_item_id = p.media_item_id
                   WHERE p.profile_id = ?1
                     AND (p.media_item_id = h.media_item_id OR e.series_id = h.media_item_id)
                     AND datetime(p.updated_at) > datetime(h.hidden_at))
             ORDER BY h.media_item_id",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// "Haven't seen it" on the rate-a-batch screen: not asked again.
    pub async fn skip_rating(&self, profile_id: i64, media_item_id: i64) -> Result<(), DbError> {
        sqlx::query(
            "INSERT OR IGNORE INTO rate_skipped (profile_id, media_item_id) VALUES (?1, ?2)",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Well-known films to rate one after another (ADR-0056's rate-a-batch screen): the most
    /// voted films with at least `min_votes`, that this profile has not rated, skipped,
    /// dismissed or finished, most voted first, from `offset`.
    pub async fn to_rate(
        &self,
        profile_id: i64,
        min_votes: i64,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT m.id FROM media_items m
             WHERE m.kind IN ('film', 'anime_film') AND m.is_adult = 0 AND m.rating_votes >= ?2
               AND NOT EXISTS (SELECT 1 FROM ratings r
                               WHERE r.profile_id = ?1 AND r.media_item_id = m.id)
               AND NOT EXISTS (SELECT 1 FROM rate_skipped s
                               WHERE s.profile_id = ?1 AND s.media_item_id = m.id)
               AND NOT EXISTS (SELECT 1 FROM dismissals d
                               WHERE d.profile_id = ?1 AND d.media_item_id = m.id)
             ORDER BY m.rating_votes DESC, m.id
             LIMIT ?4 OFFSET ?3",
        )
        .bind(profile_id)
        .bind(min_votes)
        .bind(offset)
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?)
    }

    pub async fn record_watch(
        &self,
        profile_id: i64,
        media_item_id: i64,
        watched_seconds: i64,
        completed: bool,
    ) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO watch_events (profile_id, media_item_id, watched_seconds, completed)
             VALUES (?, ?, ?, ?) RETURNING id",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(watched_seconds)
        .bind(i64::from(completed))
        .fetch_one(self.db.pool())
        .await?)
    }

    /// Every title any profile has watched to the end, by id: the Explorer extension's watched mark (Phase 21).
    pub async fn completed_titles(&self) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT media_item_id FROM watch_events WHERE completed = 1 ORDER BY media_item_id",
        )
        .fetch_all(self.db.pool())
        .await?)
    }

    /// A viewing as the player saw it end (Phase 15): seconds actually played, whether it
    /// was completed, and where it stopped.
    pub async fn record_viewing(
        &self,
        profile_id: i64,
        media_item_id: i64,
        watched_seconds: i64,
        completed: bool,
        stopped_at_seconds: i64,
    ) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO watch_events
                 (profile_id, media_item_id, watched_seconds, completed, stopped_at_seconds, ended_at)
             VALUES (?, ?, ?, ?, ?, datetime('now')) RETURNING id",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(watched_seconds)
        .bind(i64::from(completed))
        .bind(stopped_at_seconds)
        .fetch_one(self.db.pool())
        .await?)
    }

    /// A cheap fingerprint of everything the taste model reads for a profile: it changes
    /// whenever a viewing, a rating, the watchlist or a dismissal (Phase 18) changes, so a
    /// cached model can be trusted while it does not (Phase 15).
    pub async fn signal_fingerprint(&self, profile_id: i64) -> Result<String, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(id), 0) FROM watch_events WHERE profile_id = ?1)
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(rated_at), '') || '/' || COALESCE(SUM(halves * media_item_id), 0)
                    FROM title_ratings WHERE profile_id = ?1)
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(SUM(media_item_id), 0) FROM watchlist_items WHERE profile_id = ?1)
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(at), '') || '/' || COALESCE(SUM(media_item_id * length(kind)), 0)
                    FROM dismissals WHERE profile_id = ?1)",
        )
        .bind(profile_id)
        .fetch_one(self.db.pool())
        .await?)
    }

    /// A cheap fingerprint of everything a profile's Home is built from (B20, Phase 19): its
    /// [`Self::signal_fingerprint`], and what moves Home's rails without moving its taste:
    /// how far into anything it is, what it took off Continue watching, its settings (what it
    /// loves, its statements, Comfort to Adventure), the library's files and matches, the
    /// catalogue's last refresh, the regions asked, the airing schedule, and the watchlist's
    /// order (Phase 20: a title moved changes Home's watchlist rail), and what became available (its rail).
    /// A Home built while
    /// this was the same can be shown again instead of built again.
    pub async fn home_fingerprint(&self, profile_id: i64) -> Result<String, DbError> {
        let signals = self.signal_fingerprint(profile_id).await?;
        let rest: String = sqlx::query_scalar(
            "SELECT
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(updated_at), '') || '/'
                         || COALESCE(SUM(position_seconds), 0)
                    FROM playback_positions WHERE profile_id = ?1)
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(hidden_at), '') || '/'
                         || COALESCE(SUM(media_item_id), 0)
                    FROM continue_hidden WHERE profile_id = ?1)
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(updated_at), '')
                    FROM profile_settings WHERE profile_id = ?1)
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(id), 0) || '/' || COUNT(missing_since)
                         || '/' || COUNT(ignored_at)
                    FROM local_files)
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(matched_at), '') || '/'
                         || COALESCE(SUM(media_item_id), 0)
                    FROM local_file_matches)
                 || ':' ||
                 (SELECT COALESCE(group_concat(key || '=' || value, ';'), '') FROM settings
                   WHERE key IN ('catalogue.last_refresh', 'regions.last'))
                 || ':' ||
                 (SELECT COUNT(*) || '/' || COALESCE(MAX(updated_at), '') FROM airing_schedule)
                 || ':' ||
                 (SELECT COALESCE(group_concat(media_item_id, ','), '') FROM
                    (SELECT media_item_id FROM watchlist_items WHERE profile_id = ?1
                      ORDER BY position, added_at DESC, media_item_id))
                 || ':' ||
                 (SELECT COUNT(became_available_at) || '/' || COALESCE(MAX(became_available_at), '')
                    FROM title_availability)",
        )
        .bind(profile_id)
        .fetch_one(self.db.pool())
        .await?;
        Ok(format!("{signals}|{rest}"))
    }

    /// Every rating with when it was given: (title, stars 0.5 to 5, rated_at), oldest first.
    /// A show with rated seasons is one rating, their average, dated by the latest.
    pub async fn ratings(&self, profile_id: i64) -> Result<Vec<(i64, f64, String)>, DbError> {
        Ok(sqlx::query_as(
            "SELECT media_item_id, halves / 2.0, rated_at FROM title_ratings
             WHERE profile_id = ? ORDER BY rated_at, media_item_id",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Every viewing in the log, oldest first. Of what is watched; [`Self::readings`] has what is read.
    pub async fn viewings(&self, profile_id: i64) -> Result<Vec<Viewing>, DbError> {
        self.log(profile_id, "NOT IN").await
    }

    /// Every sitting with a book, a comic or a manga, oldest first (Phase 26): of a part, as an episode's is.
    pub async fn readings(&self, profile_id: i64) -> Result<Vec<Viewing>, DbError> {
        self.log(profile_id, "IN").await
    }

    async fn log(&self, profile_id: i64, which: &'static str) -> Result<Vec<Viewing>, DbError> {
        let rows: Vec<(i64, String, i64, i64, Option<i64>)> = sqlx::query_as(crate::fixed(format!(
            "SELECT w.media_item_id, w.started_at, w.watched_seconds, w.completed, w.stopped_at_seconds
             FROM watch_events w JOIN media_items m ON m.id = w.media_item_id
             WHERE w.profile_id = ? AND m.kind {which} ('manga_chapter', 'comic_issue')
             ORDER BY w.started_at, w.id"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(media_item_id, started_at, watched_seconds, completed, stopped_at_seconds)| {
                    Viewing {
                        media_item_id,
                        started_at,
                        watched_seconds,
                        completed: completed != 0,
                        stopped_at_seconds,
                    }
                },
            )
            .collect())
    }

    /// A light signal (Phase 15): "search" (opened from a search) or "detail" (a detail page
    /// opened). The same signal for the same title within a minute is one.
    pub async fn record_signal(
        &self,
        profile_id: i64,
        media_item_id: i64,
        kind: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO signals (profile_id, media_item_id, kind)
             SELECT ?1, ?2, ?3
             WHERE NOT EXISTS (SELECT 1 FROM signals WHERE profile_id = ?1 AND media_item_id = ?2
                               AND kind = ?3 AND at >= strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 minute'))",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(kind)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Signals of one kind, oldest first: (title, when).
    pub async fn signals(
        &self,
        profile_id: i64,
        kind: &str,
    ) -> Result<Vec<(i64, String)>, DbError> {
        Ok(sqlx::query_as(
            "SELECT media_item_id, at FROM signals WHERE profile_id = ? AND kind = ? ORDER BY at, id",
        )
        .bind(profile_id)
        .bind(kind)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// A watch that happened at `at` (an import, Phase 14): the date is kept, because the
    /// taste model weighs recent watching more. Importing the same file twice adds
    /// nothing: a watch of this title at this moment is recorded once. Returns whether it
    /// was new.
    pub async fn record_watch_at(
        &self,
        profile_id: i64,
        media_item_id: i64,
        watched_seconds: i64,
        completed: bool,
        at: &str,
    ) -> Result<bool, DbError> {
        let inserted = sqlx::query(
            "INSERT INTO watch_events (profile_id, media_item_id, watched_seconds, completed, started_at)
             SELECT ?1, ?2, ?3, ?4, ?5
             WHERE NOT EXISTS (SELECT 1 FROM watch_events
                               WHERE profile_id = ?1 AND media_item_id = ?2 AND started_at = ?5)",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(watched_seconds)
        .bind(i64::from(completed))
        .bind(at)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(inserted == 1)
    }

    pub async fn save_position(
        &self,
        profile_id: i64,
        position: &PlaybackPosition,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO playback_positions (
                 profile_id, media_item_id, position_seconds, duration_seconds,
                 audio_language, subtitle_language, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, datetime('now'))
             ON CONFLICT (profile_id, media_item_id) DO UPDATE
                 SET position_seconds  = excluded.position_seconds,
                     duration_seconds  = excluded.duration_seconds,
                     audio_language    = excluded.audio_language,
                     subtitle_language = excluded.subtitle_language,
                     updated_at        = datetime('now')",
        )
        .bind(profile_id)
        .bind(position.media_item_id)
        .bind(position.position_seconds)
        .bind(position.duration_seconds)
        .bind(&position.audio_language)
        .bind(&position.subtitle_language)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn position(
        &self,
        profile_id: i64,
        media_item_id: i64,
    ) -> Result<Option<PlaybackPosition>, DbError> {
        let row = sqlx::query(
            "SELECT media_item_id, position_seconds, duration_seconds,
                    audio_language, subtitle_language
             FROM playback_positions WHERE profile_id = ? AND media_item_id = ?",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .fetch_optional(self.db.pool())
        .await?;

        row.map(|row| {
            Ok(PlaybackPosition {
                media_item_id: row.try_get("media_item_id")?,
                position_seconds: row.try_get("position_seconds")?,
                duration_seconds: row.try_get("duration_seconds")?,
                audio_language: row.try_get("audio_language")?,
                subtitle_language: row.try_get("subtitle_language")?,
            })
        })
        .transpose()
    }

    /// Whether this profile has seen it through: a completed watch, or a saved position
    /// past 95% (the line continue-watching draws, for the same reason: credits).
    pub async fn finished(&self, profile_id: i64, media_item_id: i64) -> Result<bool, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM watch_events
                 WHERE profile_id = ?1 AND media_item_id = ?2 AND completed = 1
             ) OR EXISTS (
                 SELECT 1 FROM playback_positions
                 WHERE profile_id = ?1 AND media_item_id = ?2
                   AND duration_seconds IS NOT NULL
                   AND position_seconds >= (duration_seconds * 95 / 100)
             )",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .fetch_one(self.db.pool())
        .await?)
    }

    /// Mark what `scope` covers as watched or not, by hand (Appendix F, I21). Returns how
    /// many titles changed.
    ///
    /// - **Watched** records one completed viewing of each title not already finished, the
    ///   length of its running time, exactly as an imported "watched" does, and drops the
    ///   resume position so it leaves Continue watching.
    /// - **Unwatched** removes every viewing and the resume position: as if never played.
    ///   A rating is not a viewing and stays.
    pub async fn set_watched(
        &self,
        profile_id: i64,
        scope: WatchScope,
        watched: bool,
    ) -> Result<u64, DbError> {
        // The titles a scope covers, as a subquery over ?2 (a title or a series) and ?3 (a
        // season number; NULL is the episodes without one).
        let ids = match scope {
            WatchScope::Title(_) => "SELECT ?2 AS id WHERE ?3 IS NULL",
            WatchScope::Season { .. } => {
                "SELECT media_item_id AS id FROM episodes WHERE series_id = ?2 AND season_number IS ?3"
            }
            WatchScope::Series(_) => {
                "SELECT media_item_id AS id FROM episodes WHERE series_id = ?2 AND ?3 IS NULL"
            }
        };
        let (target, season) = match scope {
            WatchScope::Title(id) | WatchScope::Series(id) => (id, None),
            WatchScope::Season { series, season } => (series, season),
        };
        let mut tx = self.db.write().await?;
        let changed = if watched {
            sqlx::query(crate::fixed(format!(
                "INSERT INTO watch_events (profile_id, media_item_id, watched_seconds, completed, ended_at)
                 SELECT ?1, t.id, COALESCE(m.runtime_minutes, 0) * 60, 1, datetime('now')
                 FROM ({ids}) t JOIN media_items m ON m.id = t.id
                 WHERE NOT EXISTS (SELECT 1 FROM watch_events w
                                   WHERE w.profile_id = ?1 AND w.media_item_id = t.id AND w.completed = 1)"
            )))
            .bind(profile_id)
            .bind(target)
            .bind(season)
            .execute(&mut *tx)
            .await?
            .rows_affected()
        } else {
            sqlx::query(crate::fixed(format!(
                "DELETE FROM watch_events WHERE profile_id = ?1 AND media_item_id IN ({ids})"
            )))
            .bind(profile_id)
            .bind(target)
            .bind(season)
            .execute(&mut *tx)
            .await?
            .rows_affected()
        };
        let positions = sqlx::query(crate::fixed(format!(
            "DELETE FROM playback_positions WHERE profile_id = ?1 AND media_item_id IN ({ids})"
        )))
        .bind(profile_id)
        .bind(target)
        .bind(season)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        // Unwatching a title that was only ever part-played still changed something.
        Ok(if watched {
            changed
        } else {
            changed.max(positions)
        })
    }

    /// Which of a season's episodes this profile has seen through, by the same rule as
    /// [`Self::finished`] (Appendix F, I21: the ticks on a series' page).
    pub async fn finished_in_season(
        &self,
        profile_id: i64,
        series_id: i64,
        season: Option<i64>,
    ) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT e.media_item_id FROM episodes e
             WHERE e.series_id = ?2 AND e.season_number IS ?3
               AND (EXISTS (SELECT 1 FROM watch_events w
                            WHERE w.profile_id = ?1 AND w.media_item_id = e.media_item_id AND w.completed = 1)
                    OR EXISTS (SELECT 1 FROM playback_positions p
                               WHERE p.profile_id = ?1 AND p.media_item_id = e.media_item_id
                                 AND p.duration_seconds IS NOT NULL
                                 AND p.position_seconds >= (p.duration_seconds * 95 / 100)))
             ORDER BY e.media_item_id",
        )
        .bind(profile_id)
        .bind(series_id)
        .bind(season)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// What this profile liked, with a weight, strongest first (Phase 14's taste seed;
    /// Phase 15 builds the full model on the same signals): five stars 1.0, four and a half
    /// 0.85, four 0.7 (a show by its seasons' average), and a completed watch with no rating
    /// 0.3. Three and a half stars and below are not liking, as in MovieLens (`cf::LIKED`).
    pub async fn liked(&self, profile_id: i64) -> Result<Vec<(i64, f64)>, DbError> {
        Ok(sqlx::query_as(
            "SELECT media_item_id, 0.7 + (halves - 8) * 0.15 AS weight
             FROM title_ratings WHERE profile_id = ?1 AND halves >= 8
             UNION ALL
             SELECT DISTINCT w.media_item_id, 0.3
             FROM watch_events w
             WHERE w.profile_id = ?1 AND w.completed = 1
               AND NOT EXISTS (SELECT 1 FROM title_ratings r
                               WHERE r.profile_id = ?1 AND r.media_item_id = w.media_item_id)
             ORDER BY weight DESC, media_item_id",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Every saved position, finished or not, most recent first (Phase 16: a finished
    /// episode's show continues with the next episode, so finished ones are needed too). Of
    /// what is watched: a book's place is the Reading screen's.
    pub async fn recent_positions(
        &self,
        profile_id: i64,
        limit: i64,
    ) -> Result<Vec<PlaybackPosition>, DbError> {
        let rows = sqlx::query(
            "SELECT p.media_item_id, p.position_seconds, p.duration_seconds,
                    p.audio_language, p.subtitle_language
             FROM playback_positions p JOIN media_items m ON m.id = p.media_item_id
             WHERE p.profile_id = ? AND m.kind NOT IN ('manga_chapter', 'comic_issue')
             ORDER BY p.updated_at DESC, p.rowid DESC
             LIMIT ?",
        )
        .bind(profile_id)
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?;
        rows.into_iter().map(position_of).collect()
    }

    /// The latest position saved in any episode of one series, finished or not.
    pub async fn latest_in_series(
        &self,
        profile_id: i64,
        series_id: i64,
    ) -> Result<Option<PlaybackPosition>, DbError> {
        let row = sqlx::query(
            "SELECT p.media_item_id, p.position_seconds, p.duration_seconds,
                    p.audio_language, p.subtitle_language
             FROM playback_positions p
             JOIN episodes e ON e.media_item_id = p.media_item_id
             WHERE p.profile_id = ? AND e.series_id = ?
             ORDER BY p.updated_at DESC, p.rowid DESC
             LIMIT 1",
        )
        .bind(profile_id)
        .bind(series_id)
        .fetch_optional(self.db.pool())
        .await?;
        row.map(position_of).transpose()
    }

    /// Continue-watching, most recent first.
    pub async fn continue_watching(
        &self,
        profile_id: i64,
        limit: i64,
    ) -> Result<Vec<PlaybackPosition>, DbError> {
        let rows = sqlx::query(
            "SELECT p.media_item_id, p.position_seconds, p.duration_seconds,
                    p.audio_language, p.subtitle_language
             FROM playback_positions p JOIN media_items m ON m.id = p.media_item_id
             WHERE p.profile_id = ? AND m.kind NOT IN ('manga_chapter', 'comic_issue')
               -- Finished items are not 'continue watching'. 95% rather than 100%
               -- because credits mean almost nobody reaches the true end.
               AND (p.duration_seconds IS NULL
                    OR p.position_seconds < (p.duration_seconds * 95 / 100))
             ORDER BY p.updated_at DESC
             LIMIT ?",
        )
        .bind(profile_id)
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?;

        rows.into_iter()
            .map(|row| {
                Ok(PlaybackPosition {
                    media_item_id: row.try_get("media_item_id")?,
                    position_seconds: row.try_get("position_seconds")?,
                    duration_seconds: row.try_get("duration_seconds")?,
                    audio_language: row.try_get("audio_language")?,
                    subtitle_language: row.try_get("subtitle_language")?,
                })
            })
            .collect()
    }

    pub async fn add_to_watchlist(
        &self,
        profile_id: i64,
        media_item_id: i64,
        reason: Option<&str>,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO watchlist_items (profile_id, media_item_id, reason)
             VALUES (?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(reason)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Save a title as saved at `added_at` (an import or a sync). Already saved, it keeps the earlier day.
    pub async fn add_to_watchlist_at(
        &self,
        profile_id: i64,
        media_item_id: i64,
        added_at: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO watchlist_items (profile_id, media_item_id, added_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (profile_id, media_item_id) DO UPDATE
               SET added_at = excluded.added_at WHERE excluded.added_at < watchlist_items.added_at",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .bind(added_at)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Take a title off the watchlist. Returns whether it was on it.
    pub async fn remove_from_watchlist(
        &self,
        profile_id: i64,
        media_item_id: i64,
    ) -> Result<bool, DbError> {
        let removed =
            sqlx::query("DELETE FROM watchlist_items WHERE profile_id = ? AND media_item_id = ?")
                .bind(profile_id)
                .bind(media_item_id)
                .execute(self.db.pool())
                .await?
                .rows_affected();
        Ok(removed == 1)
    }

    pub async fn on_watchlist(&self, profile_id: i64, media_item_id: i64) -> Result<bool, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM watchlist_items WHERE profile_id = ? AND media_item_id = ?)",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .fetch_one(self.db.pool())
        .await?)
    }

    pub async fn watchlist(&self, profile_id: i64) -> Result<Vec<i64>, DbError> {
        self.saved(profile_id, "NOT IN").await
    }

    /// What is saved to read (Phase 26): kept as the watchlist is, and shown on the Reading screen.
    pub async fn to_read(&self, profile_id: i64) -> Result<Vec<i64>, DbError> {
        self.saved(profile_id, "IN").await
    }

    async fn saved(&self, profile_id: i64, which: &'static str) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(crate::fixed(format!(
            // The person's order (Phase 20): the newest at the top until they move something.
            "SELECT w.media_item_id FROM watchlist_items w JOIN media_items m ON m.id = w.media_item_id
             WHERE w.profile_id = ? AND m.kind {which} ('manga_chapter', 'comic_issue')
             ORDER BY w.position, w.added_at DESC, w.media_item_id"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, datetime('now'))
             ON CONFLICT (key) DO UPDATE
                 SET value = excluded.value, updated_at = datetime('now')",
        )
        .bind(key)
        .bind(value)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn setting(&self, key: &str) -> Result<Option<String>, DbError> {
        Ok(
            sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
                .bind(key)
                .fetch_optional(self.db.pool())
                .await?,
        )
    }

    /// A setting and when it was last written (UTC, `YYYY-MM-DD HH:MM:SS`): what Settings
    /// shows as a source's last update (ADR-0054).
    pub async fn setting_written(&self, key: &str) -> Result<Option<(String, String)>, DbError> {
        Ok(
            sqlx::query_as("SELECT value, updated_at FROM settings WHERE key = ?")
                .bind(key)
                .fetch_optional(self.db.pool())
                .await?,
        )
    }
}

fn map_profile(row: sqlx::sqlite::SqliteRow) -> Result<Profile, DbError> {
    Ok(Profile {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        is_default: row.try_get::<i64, _>("is_default")? != 0,
        avatar_colour: row.try_get("avatar_colour")?,
        is_kids: row.try_get::<i64, _>("is_kids")? != 0,
        kids_limit: row.try_get("kids_limit")?,
        last_used_at: row.try_get("last_used_at")?,
        has_pin: row.try_get::<i64, _>("has_pin")? != 0,
    })
}
