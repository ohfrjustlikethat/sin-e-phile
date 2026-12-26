//! Phase 24 (migration 0051): where the openings, recaps, credits and chapters of each copy of a film or an episode are,
//! what a person does when offered to skip them, and how they watch each show.

use std::collections::HashMap;

use sqlx::Row;

use crate::db::{Db, DbError};

/// One part of a film, in seconds from its start. `to` is None for credits that run to the end, and for a chapter.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentRow {
    pub kind: String,
    pub from: f64,
    pub to: Option<f64>,
}

/// That one copy was read: by which version of the rules, and beside which others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentRead<'a> {
    pub source: &'a str,
    pub media_item_id: i64,
    pub local_file_id: Option<i64>,
    pub rules: i64,
    pub beside: &'a str,
}

/// A film's or an episode's file on this PC, as the reader needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalTitle {
    pub media_item_id: i64,
    /// The show and its season; None for a film.
    pub series_id: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub file_id: i64,
    pub path: String,
    pub size_bytes: i64,
    pub modified_at: Option<String>,
    pub duration_seconds: Option<i64>,
}

/// What a person does when offered a skip: the offers in a row they let pass, those in a row they took, and what they
/// chose themselves (`ask`, `always` or `never`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkipHabit {
    pub passed: i64,
    pub taken: i64,
    pub chosen: Option<String>,
}

/// Appendix F, I05: how a person watches one show. An empty subtitle language is subtitles off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesPlayback {
    pub audio_language: Option<String>,
    pub audio_title: Option<String>,
    pub subtitle_language: Option<String>,
    pub subtitle_title: Option<String>,
    pub subtitle_delay_ms: i64,
}

pub struct SegmentRepository<'a> {
    db: &'a Db,
}

impl<'a> SegmentRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// What a copy was found to be made of, in place of what was known of it.
    pub async fn keep(&self, read: &SegmentRead<'_>, found: &[SegmentRow]) -> Result<(), DbError> {
        let mut tx = self.db.pool().begin().await?;
        sqlx::query("DELETE FROM segment_reads WHERE source = ?")
            .bind(read.source)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO segment_reads (source, media_item_id, local_file_id, rules, beside)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(read.source)
        .bind(read.media_item_id)
        .bind(read.local_file_id)
        .bind(read.rules)
        .bind(read.beside)
        .execute(&mut *tx)
        .await?;
        for s in found {
            sqlx::query(
                "INSERT OR REPLACE INTO segments (source, kind, from_seconds, to_seconds) VALUES (?, ?, ?, ?)",
            )
            .bind(read.source)
            .bind(&s.kind)
            .bind(s.from)
            .bind(s.to)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// What a copy is made of, in order; None if it was never read.
    pub async fn of(&self, source: &str) -> Result<Option<Vec<SegmentRow>>, DbError> {
        let read: Option<i64> =
            sqlx::query_scalar("SELECT rules FROM segment_reads WHERE source = ?")
                .bind(source)
                .fetch_optional(self.db.pool())
                .await?;
        if read.is_none() {
            return Ok(None);
        }
        let rows: Vec<(String, f64, Option<f64>)> = sqlx::query_as(
            "SELECT kind, from_seconds, to_seconds FROM segments WHERE source = ? ORDER BY from_seconds, kind",
        )
        .bind(source)
        .fetch_all(self.db.pool())
        .await?;
        let row = |(kind, from, to)| SegmentRow { kind, from, to };
        Ok(Some(rows.into_iter().map(row).collect()))
    }

    /// Every copy read so far: its source, the rules that read it, and what it was beside.
    pub async fn reads(&self) -> Result<HashMap<String, (i64, String)>, DbError> {
        let rows: Vec<(String, i64, String)> =
            sqlx::query_as("SELECT source, rules, beside FROM segment_reads")
                .fetch_all(self.db.pool())
                .await?;
        Ok(rows.into_iter().map(|(s, r, b)| (s, (r, b))).collect())
    }

    /// The files on this PC that are episodes, in their order, and then the films: only matches the library is sure of,
    /// or that a person confirmed.
    pub async fn local_titles(&self) -> Result<Vec<LocalTitle>, DbError> {
        let rows = sqlx::query(
            "SELECT m.media_item_id, e.series_id, e.season_number, e.episode_number,
                    l.id, l.path, l.size_bytes, l.modified_at, l.duration_seconds
               FROM local_file_matches m
               JOIN local_files l ON l.id = m.local_file_id AND l.missing_since IS NULL
               LEFT JOIN episodes e ON e.media_item_id = m.media_item_id
              WHERE m.is_confirmed = 1 OR m.confidence >= ?
              ORDER BY e.series_id IS NULL, e.series_id, e.season_number, e.episode_number, l.size_bytes DESC, l.id",
        )
        .bind(crate::MATCH_ACCEPTED_AT)
        .fetch_all(self.db.pool())
        .await?;
        rows.iter()
            .map(|r| {
                Ok(LocalTitle {
                    media_item_id: r.try_get(0)?,
                    series_id: r.try_get(1)?,
                    season: r.try_get(2)?,
                    episode: r.try_get(3)?,
                    file_id: r.try_get(4)?,
                    path: r.try_get(5)?,
                    size_bytes: r.try_get(6)?,
                    modified_at: r.try_get(7)?,
                    duration_seconds: r.try_get(8)?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(Into::into)
    }

    /// The shows anyone has watched an episode of, the most recent first.
    pub async fn shows_watched(&self) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT e.series_id FROM playback_positions p JOIN episodes e ON e.media_item_id = p.media_item_id
              GROUP BY e.series_id ORDER BY MAX(p.updated_at) DESC",
        )
        .fetch_all(self.db.pool())
        .await?)
    }

    /// The episodes of one season, in order, from the catalogue: which are beside each other, for a stream.
    pub async fn season_of(&self, episode_id: i64) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT o.media_item_id FROM episodes t
               JOIN episodes o ON o.series_id = t.series_id AND o.season_number IS t.season_number
              WHERE t.media_item_id = ? ORDER BY o.episode_number, o.media_item_id",
        )
        .bind(episode_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    pub async fn habit(&self, profile_id: i64, kind: &str) -> Result<SkipHabit, DbError> {
        let row: Option<(i64, i64, Option<String>)> = sqlx::query_as(
            "SELECT passed, taken, chosen FROM skip_habits WHERE profile_id = ? AND kind = ?",
        )
        .bind(profile_id)
        .bind(kind)
        .fetch_optional(self.db.pool())
        .await?;
        let habit = |(passed, taken, chosen)| SkipHabit {
            passed,
            taken,
            chosen,
        };
        Ok(row.map(habit).unwrap_or_default())
    }

    /// An offer was taken, or let pass; either ends a run of the other.
    pub async fn note_offer(
        &self,
        profile_id: i64,
        kind: &str,
        taken: bool,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO skip_habits (profile_id, kind, passed, taken) VALUES (?1, ?2, 1 - ?3, ?3)
             ON CONFLICT (profile_id, kind) DO UPDATE SET
                passed = CASE WHEN ?3 = 1 THEN 0 ELSE passed + 1 END,
                taken  = CASE WHEN ?3 = 1 THEN taken + 1 ELSE 0 END",
        )
        .bind(profile_id)
        .bind(kind)
        .bind(i64::from(taken))
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// What they chose in Settings or in the player; None learns from them again. The counts start over either way.
    pub async fn choose_skip(
        &self,
        profile_id: i64,
        kind: &str,
        chosen: Option<&str>,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO skip_habits (profile_id, kind, chosen) VALUES (?, ?, ?)
             ON CONFLICT (profile_id, kind) DO UPDATE SET chosen = excluded.chosen, passed = 0, taken = 0",
        )
        .bind(profile_id)
        .bind(kind)
        .bind(chosen)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn playback_of(
        &self,
        profile_id: i64,
        series_id: i64,
    ) -> Result<SeriesPlayback, DbError> {
        let row = sqlx::query(
            "SELECT audio_language, audio_title, subtitle_language, subtitle_title, subtitle_delay_ms
               FROM series_playback WHERE profile_id = ? AND series_id = ?",
        )
        .bind(profile_id)
        .bind(series_id)
        .fetch_optional(self.db.pool())
        .await?;
        let Some(r) = row else {
            return Ok(SeriesPlayback::default());
        };
        Ok(SeriesPlayback {
            audio_language: r.try_get(0)?,
            audio_title: r.try_get(1)?,
            subtitle_language: r.try_get(2)?,
            subtitle_title: r.try_get(3)?,
            subtitle_delay_ms: r.try_get(4)?,
        })
    }

    pub async fn set_playback(
        &self,
        profile_id: i64,
        series_id: i64,
        p: &SeriesPlayback,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO series_playback (profile_id, series_id, audio_language, audio_title, subtitle_language,
                                          subtitle_title, subtitle_delay_ms)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (profile_id, series_id) DO UPDATE SET
                audio_language = excluded.audio_language, audio_title = excluded.audio_title,
                subtitle_language = excluded.subtitle_language, subtitle_title = excluded.subtitle_title,
                subtitle_delay_ms = excluded.subtitle_delay_ms, updated_at = datetime('now')",
        )
        .bind(profile_id)
        .bind(series_id)
        .bind(&p.audio_language)
        .bind(&p.audio_title)
        .bind(&p.subtitle_language)
        .bind(&p.subtitle_title)
        .bind(p.subtitle_delay_ms)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }
}
