//! Phase 25 (migration 0052): the playlists people added, their channels and guide, each profile's favourites and what
//! they watched lately, and recordings. What is in an address is wrapped by the caller (`secrets.rs`) before it comes
//! here, and nothing here can read it.

use std::collections::{HashMap, HashSet};

use sqlx::sqlite::SqliteRow;
use sqlx::{QueryBuilder, Row, Sqlite};

use crate::db::{Db, DbError};

/// A playlist or a service, as it is added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewLiveSource<'a> {
    /// `address`, `file` or `account`.
    pub kind: &'a str,
    pub name: &'a str,
    pub address: Option<&'a str>,
    pub secret: Option<&'a [u8]>,
    /// The guide's address, in the clear or wrapped.
    pub guide: Option<&'a str>,
    pub guide_secret: Option<&'a [u8]>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveSource {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub address: Option<String>,
    pub secret: Option<Vec<u8>>,
    pub guide: Option<String>,
    pub guide_secret: Option<Vec<u8>>,
    pub at_once: Option<i64>,
    pub ends: Option<i64>,
    pub read_at: Option<i64>,
    pub guide_read_at: Option<i64>,
    pub guide_until: Option<i64>,
    pub trouble: Option<String>,
    pub guide_trouble: Option<String>,
    pub channels: i64,
}

/// A channel, as a reading of its list gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListedChannel {
    pub known_by: String,
    pub number: Option<i64>,
    pub name: String,
    pub picture: Option<String>,
    pub category: Option<String>,
    pub country: Option<String>,
    pub language: Option<String>,
    pub logo: Option<String>,
    pub given_id: Option<String>,
    pub kept_days: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveChannel {
    pub id: i64,
    pub source_id: i64,
    pub known_by: String,
    pub number: Option<i64>,
    pub name: String,
    pub picture: Option<String>,
    pub category: Option<String>,
    pub country: Option<String>,
    pub logo: Option<String>,
    pub guide_id: Option<String>,
    pub kept_days: i64,
    pub gone: bool,
    pub dead_at: Option<i64>,
    pub dead_why: Option<String>,
    pub favourite: bool,
}

/// A channel to be found in a guide: `given_id` is the id its list says it has there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToMatch {
    pub id: i64,
    pub name: String,
    pub given_id: Option<String>,
    pub country: Option<String>,
    pub kept_days: i64,
}

/// Which channels are asked for, and in what order: a list's own, except favourites (the person's) and lately watched
/// (the last first).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelsAsked<'a> {
    pub profile_id: i64,
    pub of: ChannelsOf,
    pub category: Option<&'a str>,
    pub country: Option<&'a str>,
    pub source_id: Option<i64>,
    /// Part of a name, or of what is on between `now` and a day later.
    pub text: Option<&'a str>,
    pub now: i64,
    /// Channels that failed to answer after this moment are left out.
    pub hide_dead_since: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChannelsOf {
    #[default]
    All,
    Favourites,
    Recent,
}

/// How many channels there are of each kind, most first; `None` is the ones whose list does not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelCounts {
    pub all: i64,
    pub favourites: i64,
    pub recent: i64,
    pub categories: Vec<(String, i64)>,
    pub countries: Vec<(String, i64)>,
    /// The most days any channel's past is kept, and when the guides end.
    pub kept_days: i64,
    pub guide_until: Option<i64>,
}

/// One programme. Times are seconds since 1970; a `stop` of 0 is one the guide did not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveProgramme {
    pub guide_id: String,
    pub start: i64,
    pub stop: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub about: Option<String>,
    pub category: Option<String>,
    pub year: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub new: bool,
    pub media_item_id: Option<i64>,
}

/// A name in the guide that may be a title of the catalogue's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuideName {
    pub title: String,
    pub year: Option<i64>,
    pub category: Option<String>,
    /// It has an episode's number.
    pub episodic: bool,
    /// How long it is on, in seconds, at its longest.
    pub seconds: i64,
}

/// A title of the catalogue's that is on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnAir {
    pub media_item_id: i64,
    pub channel_id: i64,
    pub channel: String,
    pub start: i64,
    pub stop: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewRecording {
    pub channel_id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub category: Option<String>,
    pub year: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub media_item_id: Option<i64>,
    pub start: i64,
    pub stop: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recording {
    pub id: i64,
    pub channel_id: Option<i64>,
    pub channel: String,
    pub what: NewRecording,
    pub state: String,
    pub why: Option<String>,
    pub files: Vec<String>,
    pub bytes: i64,
}

/// How many recordings are kept in the list once they are over.
const RECORDINGS_LISTED: i64 = 200;
/// Channels lately watched, for one profile.
const RECENTS: i64 = 20;

pub struct LiveRepository<'a> {
    db: &'a Db,
}

const CHANNEL: &str =
    "c.id, c.source_id, c.known_by, c.number, c.name, c.picture, c.category, c.country, c.logo, \
     c.guide_id, c.kept_days, c.gone, c.dead_at, c.dead_why, f.channel_id IS NOT NULL AS favourite";

fn channel(r: &SqliteRow) -> LiveChannel {
    LiveChannel {
        id: r.get("id"),
        source_id: r.get("source_id"),
        known_by: r.get("known_by"),
        number: r.get("number"),
        name: r.get("name"),
        picture: r.get("picture"),
        category: r.get("category"),
        country: r.get("country"),
        logo: r.get("logo"),
        guide_id: r.get("guide_id"),
        kept_days: r.get("kept_days"),
        gone: r.get("gone"),
        dead_at: r.get("dead_at"),
        dead_why: r.get("dead_why"),
        favourite: r.get("favourite"),
    }
}

fn programme(r: &SqliteRow) -> LiveProgramme {
    LiveProgramme {
        guide_id: r.get("guide_id"),
        start: r.get("start"),
        stop: r.get("stop"),
        title: r.get("title"),
        subtitle: r.get("subtitle"),
        about: r.get("about"),
        category: r.get("category"),
        year: r.get("year"),
        season: r.get("season"),
        episode: r.get("episode"),
        new: r.get("new"),
        media_item_id: r.get("media_item_id"),
    }
}

fn recording(r: &SqliteRow) -> Recording {
    let files: String = r.get("files");
    Recording {
        id: r.get("id"),
        channel_id: r.get("channel_id"),
        channel: r.get("channel"),
        what: NewRecording {
            channel_id: r.get::<Option<i64>, _>("channel_id").unwrap_or(0),
            title: r.get("title"),
            subtitle: r.get("subtitle"),
            category: r.get("category"),
            year: r.get("year"),
            season: r.get("season"),
            episode: r.get("episode"),
            media_item_id: r.get("media_item_id"),
            start: r.get("start"),
            stop: r.get("stop"),
        },
        state: r.get("state"),
        why: r.get("why"),
        files: files.lines().map(str::to_owned).collect(),
        bytes: r.get("bytes"),
    }
}

/// `text` as a LIKE pattern that finds it anywhere, with LIKE's own signs taken as themselves.
fn anywhere(text: &str) -> String {
    let text = text.trim().replace('\\', "\\\\");
    format!("%{}%", text.replace('%', "\\%").replace('_', "\\_"))
}

impl<'a> LiveRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    pub async fn add_source(&self, s: &NewLiveSource<'_>) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO live_sources (kind, name, address, secret, guide, guide_secret) VALUES (?, ?, ?, ?, ?, ?)
             RETURNING id",
        )
        .bind(s.kind)
        .bind(s.name)
        .bind(s.address)
        .bind(s.secret)
        .bind(s.guide)
        .bind(s.guide_secret)
        .fetch_one(self.db.pool())
        .await?)
    }

    pub async fn sources(&self) -> Result<Vec<LiveSource>, DbError> {
        let rows = sqlx::query(
            "SELECT s.id, s.kind, s.name, s.address, s.secret, s.guide, s.guide_secret, s.at_once, s.ends, s.read_at, s.guide_read_at,
                    s.guide_until, s.trouble, s.guide_trouble,
                    (SELECT COUNT(*) FROM live_channels c WHERE c.source_id = s.id AND c.gone = 0) AS channels
               FROM live_sources s ORDER BY s.id",
        )
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .iter()
            .map(|r| LiveSource {
                id: r.get("id"),
                kind: r.get("kind"),
                name: r.get("name"),
                address: r.get("address"),
                secret: r.get("secret"),
                guide: r.get("guide"),
                guide_secret: r.get("guide_secret"),
                at_once: r.get("at_once"),
                ends: r.get("ends"),
                read_at: r.get("read_at"),
                guide_read_at: r.get("guide_read_at"),
                guide_until: r.get("guide_until"),
                trouble: r.get("trouble"),
                guide_trouble: r.get("guide_trouble"),
                channels: r.get("channels"),
            })
            .collect())
    }

    pub async fn rename_source(&self, id: i64, name: &str) -> Result<(), DbError> {
        sqlx::query("UPDATE live_sources SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// The guide's address the person gave, in the clear or wrapped; neither for the ones the list names itself.
    pub async fn set_guide(
        &self,
        id: i64,
        guide: Option<&str>,
        secret: Option<&[u8]>,
    ) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE live_sources SET guide = ?, guide_secret = ?, guide_trouble = NULL WHERE id = ?",
        )
        .bind(guide)
        .bind(secret)
        .bind(id)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Where it is and how to sign in, entered again: the old could not be read on this PC, or the service changed it.
    pub async fn move_source(
        &self,
        id: i64,
        address: Option<&str>,
        secret: Option<&[u8]>,
    ) -> Result<(), DbError> {
        sqlx::query("UPDATE live_sources SET address = ?, secret = ?, trouble = NULL WHERE id = ?")
            .bind(address)
            .bind(secret)
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// The playlist, its channels, its guide, and everybody's favourites among them. Recordings stay.
    pub async fn remove_source(&self, id: i64) -> Result<(), DbError> {
        sqlx::query("DELETE FROM live_sources WHERE id = ?")
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// What a service says of the account.
    pub async fn set_standing(
        &self,
        id: i64,
        at_once: Option<i64>,
        ends: Option<i64>,
    ) -> Result<(), DbError> {
        sqlx::query("UPDATE live_sources SET at_once = ?, ends = ? WHERE id = ?")
            .bind(at_once)
            .bind(ends)
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// Why the list, or the guide, could not be read; what was read before stays.
    pub async fn set_trouble(
        &self,
        id: i64,
        guide: bool,
        why: Option<&str>,
    ) -> Result<(), DbError> {
        let set = if guide {
            "UPDATE live_sources SET guide_trouble = ? WHERE id = ?"
        } else {
            "UPDATE live_sources SET trouble = ? WHERE id = ?"
        };
        sqlx::query(set)
            .bind(why)
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// Where a source's channels play from, wrapped.
    pub async fn plays(&self, source_id: i64) -> Result<Option<Vec<u8>>, DbError> {
        let found: Option<Option<Vec<u8>>> =
            sqlx::query_scalar("SELECT plays FROM live_sources WHERE id = ?")
                .bind(source_id)
                .fetch_optional(self.db.pool())
                .await?;
        Ok(found.flatten())
    }

    /// A new reading of a source's list, in place of the last. A channel in both keeps its id, its place among the
    /// favourites and its guide; one no longer listed goes, unless somebody chose it: that one stays, marked.
    pub async fn replace_channels(
        &self,
        source_id: i64,
        listed: &[ListedChannel],
        plays: &[u8],
        now: i64,
    ) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query("UPDATE live_channels SET gone = 1 WHERE source_id = ?")
            .bind(source_id)
            .execute(&mut *tx)
            .await?;
        for (place, c) in listed.iter().enumerate() {
            sqlx::query(
                "INSERT INTO live_channels
                     (source_id, known_by, place, number, name, picture, category, country, language, logo, given_id,
                      kept_days)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (source_id, known_by) DO UPDATE SET
                     place = excluded.place, number = excluded.number, name = excluded.name,
                     picture = excluded.picture, category = excluded.category, country = excluded.country,
                     language = excluded.language, logo = excluded.logo, given_id = excluded.given_id,
                     kept_days = excluded.kept_days, gone = 0",
            )
            .bind(source_id)
            .bind(&c.known_by)
            .bind(place as i64)
            .bind(c.number)
            .bind(&c.name)
            .bind(&c.picture)
            .bind(&c.category)
            .bind(&c.country)
            .bind(&c.language)
            .bind(&c.logo)
            .bind(&c.given_id)
            .bind(c.kept_days)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "DELETE FROM live_channels WHERE source_id = ? AND gone = 1
                AND id NOT IN (SELECT channel_id FROM live_favourites)",
        )
        .bind(source_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE live_sources SET plays = ?, read_at = ?, trouble = NULL WHERE id = ?")
            .bind(plays)
            .bind(now)
            .bind(source_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Every channel of a source, for finding it in a guide.
    pub async fn to_match(&self, source_id: i64) -> Result<Vec<ToMatch>, DbError> {
        let rows = sqlx::query(
            "SELECT id, name, given_id, country, kept_days FROM live_channels
              WHERE source_id = ? AND gone = 0 ORDER BY place",
        )
        .bind(source_id)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .iter()
            .map(|r| ToMatch {
                id: r.get("id"),
                name: r.get("name"),
                given_id: r.get("given_id"),
                country: r.get("country"),
                kept_days: r.get("kept_days"),
            })
            .collect())
    }

    /// Programmes, over whatever was there at the same time on the same channel. The guide is read a piece at a time,
    /// so nothing waits long for the database.
    pub async fn add_programmes(
        &self,
        source_id: i64,
        programmes: &[LiveProgramme],
    ) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        for p in programmes {
            sqlx::query(
                "INSERT INTO live_programmes
                     (source_id, guide_id, start, stop, title, subtitle, about, category, year, season, episode, new)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (source_id, guide_id, start) DO UPDATE SET
                     media_item_id = CASE WHEN title = excluded.title THEN media_item_id END,
                     stop = excluded.stop, title = excluded.title, subtitle = excluded.subtitle,
                     about = excluded.about, category = excluded.category, year = excluded.year,
                     season = excluded.season, episode = excluded.episode, new = excluded.new",
            )
            .bind(source_id)
            .bind(&p.guide_id)
            .bind(p.start)
            .bind(p.stop)
            .bind(&p.title)
            .bind(&p.subtitle)
            .bind(&p.about)
            .bind(&p.category)
            .bind(p.year)
            .bind(p.season)
            .bind(p.episode)
            .bind(p.new)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// A guide has been read to its end: which of its channels is which, and `starts`, every programme it has, so that
    /// what it no longer says is taken out. Programmes over before `from` go too, and one that never said when it ends
    /// ends as the next begins.
    pub async fn finish_guide(
        &self,
        source_id: i64,
        matched: &[(i64, String)],
        starts: &HashMap<String, HashSet<i64>>,
        from: i64,
        now: i64,
    ) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query("UPDATE live_channels SET guide_id = NULL WHERE source_id = ?")
            .bind(source_id)
            .execute(&mut *tx)
            .await?;
        for (id, guide_id) in matched {
            sqlx::query("UPDATE live_channels SET guide_id = ? WHERE id = ? AND source_id = ?")
                .bind(guide_id)
                .bind(id)
                .bind(source_id)
                .execute(&mut *tx)
                .await?;
        }
        let have: Vec<(String, i64)> =
            sqlx::query_as("SELECT guide_id, start FROM live_programmes WHERE source_id = ?")
                .bind(source_id)
                .fetch_all(&mut *tx)
                .await?;
        for (guide_id, start) in have {
            let still = starts.get(&guide_id).is_some_and(|s| s.contains(&start));
            if !still {
                sqlx::query("DELETE FROM live_programmes WHERE source_id = ? AND guide_id = ? AND start = ?")
                    .bind(source_id)
                    .bind(&guide_id)
                    .bind(start)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        sqlx::query(
            "UPDATE live_programmes AS p SET stop = COALESCE(
                 (SELECT MIN(n.start) FROM live_programmes n
                   WHERE n.source_id = p.source_id AND n.guide_id = p.guide_id AND n.start > p.start),
                 p.start + 3600)
              WHERE p.source_id = ? AND p.stop = 0",
        )
        .bind(source_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM live_programmes WHERE source_id = ? AND stop <= ?")
            .bind(source_id)
            .bind(from)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE live_sources SET guide_read_at = ?1, guide_trouble = NULL,
                    guide_until = (SELECT MAX(stop) FROM live_programmes WHERE source_id = ?2)
              WHERE id = ?2",
        )
        .bind(now)
        .bind(source_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    fn asked<'q>(select: &str, a: &ChannelsAsked<'q>) -> QueryBuilder<Sqlite> {
        let mut q = QueryBuilder::new(format!(
            "SELECT {select} FROM live_channels c LEFT JOIN live_favourites f ON f.channel_id = c.id AND f.profile_id = "
        ));
        q.push_bind(a.profile_id);
        if a.of == ChannelsOf::Recent {
            q.push(" JOIN live_recents r ON r.channel_id = c.id AND r.profile_id = ");
            q.push_bind(a.profile_id);
        }
        q.push(match a.of {
            ChannelsOf::Favourites => " WHERE f.channel_id IS NOT NULL",
            ChannelsOf::All | ChannelsOf::Recent => " WHERE c.gone = 0",
        });
        if let Some(category) = a.category {
            q.push(" AND c.category = ").push_bind(category.to_owned());
        }
        if let Some(country) = a.country {
            q.push(" AND c.country = ").push_bind(country.to_owned());
        }
        if let Some(source) = a.source_id {
            q.push(" AND c.source_id = ").push_bind(source);
        }
        if let Some(since) = a.hide_dead_since {
            q.push(" AND (c.dead_at IS NULL OR c.dead_at < ")
                .push_bind(since)
                .push(")");
        }
        if let Some(text) = a.text.map(str::trim).filter(|t| !t.is_empty()) {
            let text = anywhere(text);
            q.push(" AND (c.name LIKE ").push_bind(text.clone());
            // Each channel's own next day, down the guide's key: 20 ms for 5,000 channels and 429,000 programmes, where
            // reading the whole guide took 70 and an index for it doubled the time a guide takes to write. (What has
            // been on for more than a day is not looked for.)
            q.push(
                " ESCAPE '\\' OR EXISTS (SELECT 1 FROM live_programmes p
                    WHERE p.source_id = c.source_id AND p.guide_id = c.guide_id AND p.start > ",
            );
            q.push_bind(a.now - 86_400)
                .push(" AND p.start < ")
                .push_bind(a.now + 86_400);
            q.push(" AND p.stop > ").push_bind(a.now);
            q.push(" AND p.title LIKE ")
                .push_bind(text)
                .push(" ESCAPE '\\'))");
        }
        q
    }

    fn order(q: &mut QueryBuilder<Sqlite>, of: ChannelsOf) {
        q.push(match of {
            ChannelsOf::All => " ORDER BY c.source_id, c.place",
            ChannelsOf::Favourites => " ORDER BY f.place, c.id",
            ChannelsOf::Recent => " ORDER BY r.watched_at DESC",
        });
    }

    /// The channels asked for, `count` of them from `from`, and how many there are in all.
    pub async fn channels(
        &self,
        asked: &ChannelsAsked<'_>,
        from: i64,
        count: i64,
    ) -> Result<(i64, Vec<LiveChannel>), DbError> {
        let total: i64 = Self::asked("COUNT(*)", asked)
            .build_query_scalar()
            .fetch_one(self.db.pool())
            .await?;
        let mut q = Self::asked(CHANNEL, asked);
        Self::order(&mut q, asked.of);
        q.push(" LIMIT ")
            .push_bind(count)
            .push(" OFFSET ")
            .push_bind(from);
        let rows = q.build().fetch_all(self.db.pool()).await?;
        Ok((total, rows.iter().map(channel).collect()))
    }

    /// The same channels' ids and numbers, in the same order: the next one up, and the one a number names.
    pub async fn channel_order(
        &self,
        asked: &ChannelsAsked<'_>,
    ) -> Result<Vec<(i64, Option<i64>)>, DbError> {
        let mut q = Self::asked("c.id, c.number", asked);
        Self::order(&mut q, asked.of);
        Ok(q.build_query_as().fetch_all(self.db.pool()).await?)
    }

    pub async fn channel(&self, profile_id: i64, id: i64) -> Result<Option<LiveChannel>, DbError> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {CHANNEL} FROM live_channels c
               LEFT JOIN live_favourites f ON f.channel_id = c.id AND f.profile_id = ? WHERE c.id = ?"
        )))
        .bind(profile_id)
        .bind(id)
        .fetch_optional(self.db.pool())
        .await?;
        Ok(row.as_ref().map(channel))
    }

    pub async fn channel_counts(&self, profile_id: i64) -> Result<ChannelCounts, DbError> {
        let (all, favourites, recent, kept_days, guide_until) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM live_channels WHERE gone = 0),
                    (SELECT COUNT(*) FROM live_favourites WHERE profile_id = ?1),
                    (SELECT COUNT(*) FROM live_recents WHERE profile_id = ?1),
                    (SELECT COALESCE(MAX(kept_days), 0) FROM live_channels WHERE gone = 0),
                    (SELECT MAX(guide_until) FROM live_sources)",
        )
        .bind(profile_id)
        .fetch_one(self.db.pool())
        .await?;
        let categories = sqlx::query_as(
            "SELECT category, COUNT(*) AS n FROM live_channels WHERE gone = 0 AND category IS NOT NULL
              GROUP BY category ORDER BY MIN(source_id), MIN(place)",
        )
        .fetch_all(self.db.pool())
        .await?;
        let countries = sqlx::query_as(
            "SELECT country, COUNT(*) AS n FROM live_channels WHERE gone = 0 AND country IS NOT NULL
              GROUP BY country ORDER BY n DESC, country",
        )
        .fetch_all(self.db.pool())
        .await?;
        Ok(ChannelCounts {
            all,
            favourites,
            recent,
            categories,
            countries,
            kept_days,
            guide_until,
        })
    }

    /// What is on some channels of one source, still on after `from` and starting before `until`, in order.
    pub async fn programmes(
        &self,
        source_id: i64,
        guide_ids: &[String],
        from: i64,
        until: i64,
    ) -> Result<Vec<LiveProgramme>, DbError> {
        let mut out = Vec::new();
        for guide_id in guide_ids {
            let rows = sqlx::query(
                "SELECT guide_id, start, stop, title, subtitle, about, category, year, season, episode, new,
                        media_item_id
                   FROM live_programmes
                  WHERE source_id = ? AND guide_id = ? AND start < ? AND stop > ? ORDER BY start",
            )
            .bind(source_id)
            .bind(guide_id)
            .bind(until)
            .bind(from)
            .fetch_all(self.db.pool())
            .await?;
            out.extend(rows.iter().map(programme));
        }
        Ok(out)
    }

    /// Names in the guide not yet looked for in the catalogue, among what may be a film or an episode.
    pub async fn unplaced(&self, now: i64) -> Result<Vec<GuideName>, DbError> {
        let rows = sqlx::query(
            "SELECT title, year, MIN(category) AS category, MAX(episode IS NOT NULL) AS episodic,
                    MAX(stop - start) AS seconds
               FROM live_programmes WHERE media_item_id IS NULL AND stop > ? GROUP BY title, year",
        )
        .bind(now)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .iter()
            .map(|r| GuideName {
                title: r.get("title"),
                year: r.get("year"),
                category: r.get("category"),
                episodic: r.get("episodic"),
                seconds: r.get("seconds"),
            })
            .collect())
    }

    /// Names in the guide and the catalogue's titles they are.
    pub async fn place(&self, found: &[(String, Option<i64>, i64)]) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query(
            "CREATE TEMP TABLE IF NOT EXISTS live_found (title TEXT, year INTEGER, item INTEGER)",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM live_found")
            .execute(&mut *tx)
            .await?;
        for (title, year, item) in found {
            sqlx::query("INSERT INTO live_found VALUES (?, ?, ?)")
                .bind(title)
                .bind(year)
                .bind(item)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("CREATE INDEX IF NOT EXISTS temp.idx_live_found ON live_found (title)")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE live_programmes SET media_item_id = f.item FROM live_found f
              WHERE live_programmes.title = f.title AND live_programmes.year IS f.year",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM live_found")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The catalogue's titles that are on some channel, still on after `from` and starting before `until`.
    pub async fn on_air(&self, from: i64, until: i64) -> Result<Vec<OnAir>, DbError> {
        let rows: Vec<(i64, i64, String, i64, i64)> = sqlx::query_as(
            "SELECT p.media_item_id, c.id, c.name, p.start, p.stop
               FROM live_programmes p
               JOIN live_channels c ON c.source_id = p.source_id AND c.guide_id = p.guide_id AND c.gone = 0
              WHERE p.media_item_id IS NOT NULL AND p.start < ? AND p.stop > ?
              ORDER BY p.start, c.source_id, c.place",
        )
        .bind(until)
        .bind(from)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(media_item_id, channel_id, channel, start, stop)| OnAir {
                media_item_id,
                channel_id,
                channel,
                start,
                stop,
            })
            .collect())
    }

    /// Choose a channel (after the ones already chosen), or stop choosing it.
    pub async fn set_favourite(
        &self,
        profile_id: i64,
        channel_id: i64,
        on: bool,
    ) -> Result<(), DbError> {
        let query = if on {
            "INSERT OR IGNORE INTO live_favourites (profile_id, channel_id, place)
             SELECT ?1, ?2, COALESCE(MAX(place), 0) + 1 FROM live_favourites WHERE profile_id = ?1"
        } else {
            "DELETE FROM live_favourites WHERE profile_id = ?1 AND channel_id = ?2"
        };
        sqlx::query(query)
            .bind(profile_id)
            .bind(channel_id)
            .execute(self.db.pool())
            .await?;
        // One its list no longer has was only here because it was chosen.
        sqlx::query(
            "DELETE FROM live_channels WHERE id = ? AND gone = 1 AND id NOT IN (SELECT channel_id FROM live_favourites)",
        )
        .bind(channel_id)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// The favourites in the order given; any not named keep their order after them.
    pub async fn order_favourites(
        &self,
        profile_id: i64,
        channel_ids: &[i64],
    ) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query("UPDATE live_favourites SET place = place + 1000000 WHERE profile_id = ?")
            .bind(profile_id)
            .execute(&mut *tx)
            .await?;
        for (place, id) in channel_ids.iter().enumerate() {
            sqlx::query(
                "UPDATE live_favourites SET place = ? WHERE profile_id = ? AND channel_id = ?",
            )
            .bind(place as i64 + 1)
            .bind(profile_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// A profile watched a channel: the first of its lately watched, which are the last twenty.
    pub async fn watched(&self, profile_id: i64, channel_id: i64, now: i64) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query("INSERT OR REPLACE INTO live_recents (profile_id, channel_id, watched_at) VALUES (?, ?, ?)")
            .bind(profile_id)
            .bind(channel_id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "DELETE FROM live_recents WHERE profile_id = ?1 AND channel_id NOT IN
                 (SELECT channel_id FROM live_recents WHERE profile_id = ?1 ORDER BY watched_at DESC LIMIT ?2)",
        )
        .bind(profile_id)
        .bind(RECENTS)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// A channel did not answer, and why; or it did.
    pub async fn mark(&self, channel_id: i64, dead: Option<(&str, i64)>) -> Result<(), DbError> {
        sqlx::query("UPDATE live_channels SET dead_at = ?, dead_why = ? WHERE id = ?")
            .bind(dead.map(|(_, at)| at))
            .bind(dead.map(|(why, _)| why))
            .bind(channel_id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    pub async fn add_recording(&self, r: &NewRecording) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO live_recordings
                 (channel_id, channel, title, subtitle, category, year, season, episode, media_item_id, start, stop)
             SELECT c.id, c.name, ?, ?, ?, ?, ?, ?, ?, ?, ? FROM live_channels c WHERE c.id = ? RETURNING id",
        )
        .bind(&r.title)
        .bind(&r.subtitle)
        .bind(&r.category)
        .bind(r.year)
        .bind(r.season)
        .bind(r.episode)
        .bind(r.media_item_id)
        .bind(r.start)
        .bind(r.stop)
        .bind(r.channel_id)
        .fetch_one(self.db.pool())
        .await?)
    }

    /// Recordings: those still to come and being made, in order, then the ones that are over, the last first.
    pub async fn recordings(&self) -> Result<Vec<Recording>, DbError> {
        let rows = sqlx::query(
            "SELECT * FROM live_recordings
              ORDER BY state NOT IN ('waiting', 'recording'),
                       CASE WHEN state IN ('waiting', 'recording') THEN start ELSE -start END, id LIMIT ?",
        )
        .bind(RECORDINGS_LISTED)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows.iter().map(recording).collect())
    }

    pub async fn recording(&self, id: i64) -> Result<Option<Recording>, DbError> {
        let row = sqlx::query("SELECT * FROM live_recordings WHERE id = ?")
            .bind(id)
            .fetch_optional(self.db.pool())
            .await?;
        Ok(row.as_ref().map(recording))
    }

    /// How a recording goes: its state, why if it is not as it should be, the files made and how large they are.
    pub async fn note_recording(
        &self,
        id: i64,
        state: &str,
        why: Option<&str>,
        files: &[String],
        bytes: i64,
    ) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE live_recordings SET state = ?, why = ?, files = ?, bytes = ? WHERE id = ?",
        )
        .bind(state)
        .bind(why)
        .bind(files.join("\n"))
        .bind(bytes)
        .bind(id)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// When it is to run from and to: moved because the guide moved its programme, or stopped early.
    pub async fn move_recording(&self, id: i64, start: i64, stop: i64) -> Result<(), DbError> {
        sqlx::query("UPDATE live_recordings SET start = ?, stop = ? WHERE id = ?")
            .bind(start)
            .bind(stop)
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// Off the list. The files it made are the caller's to keep or delete.
    pub async fn remove_recording(&self, id: i64) -> Result<(), DbError> {
        sqlx::query("DELETE FROM live_recordings WHERE id = ?")
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_search_among_the_channels_reads_each_ones_own_day_and_not_the_guide() {
        let db = Db::in_memory().await.unwrap();
        let asked = ChannelsAsked {
            text: Some("sunrise"),
            ..Default::default()
        };
        let search = LiveRepository::asked("c.id", &asked);
        let plan = format!("EXPLAIN QUERY PLAN {}", search.sql().as_str());
        let rows: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(plan))
            .fetch_all(db.pool())
            .await
            .unwrap();
        assert!(
            rows.iter().any(|r| r
                .3
                .contains("PRIMARY KEY (source_id=? AND guide_id=? AND start>? AND start<?)")),
            "{rows:?}"
        );
    }
}
