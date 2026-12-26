//! One sync of a profile with AniList: the list read whole, each line put with the work it is of, and each work settled
//! ([`super::settle`]). What is learnt is written here first, and only then is anything said there.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::Mutex;

use sinephile_metadata_api::anilist::plain as plain_text;
use sinephile_metadata_api::Transport;
use sinephile_persistence::model::{Form, IdSource};
use sinephile_persistence::repositories::{
    Link, Maker, MediaRepository, NewWork, Numbers, Part, ProfileRepository, SyncRepository,
    SyncState, Work, WorkRepository,
};
use sinephile_persistence::time::{iso_of, secs_of_any, sql_of};
use sinephile_persistence::{Db, TitleVariant};
use sinephile_works::genres::genres;
use sinephile_works::{plain, same_person, Guess, WorkIndex};

use super::api::{Client, Line, ListError, Media, WORKS};
use super::settle::{settle, Far, Here, Last, Length, Settled, Status};
use super::SERVICE;

/// Works looked for by name in one sync: each is a question, and there are thirty a minute for everything.
const LOOKED_FOR: usize = 20;
/// Days before one AniList did not have is looked for again.
const LOOK_AGAIN: i64 = 30;
/// Chapters read before somebody is reading a thing, and not trying it.
const TRIED: i64 = 3;

/// What one sync moved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Works read further there than here.
    pub read_in: usize,
    /// Works AniList was told of, or told more of.
    pub read_out: usize,
    pub ratings_in: usize,
    pub ratings_out: usize,
    pub saved_in: usize,
    pub saved_out: usize,
    /// Works on the list that the catalogue did not have, and has now.
    pub added: usize,
    pub conflicts: usize,
    /// Works read here that AniList does not seem to have.
    pub unplaced: usize,
    /// Works still to be told of.
    pub waiting: usize,
    pub error: Option<String>,
}

/// Sync one profile at `now`, `pause` between questions.
pub async fn sync(
    db: &Db,
    http: &dyn Transport,
    profile: i64,
    now: i64,
    pause: Duration,
) -> Result<Report, ListError> {
    // Two at once would each find the other's half done.
    static ONE: Mutex<()> = Mutex::const_new(());
    let _one = ONE.lock().await;
    let token = super::token(db, profile)
        .await?
        .ok_or(ListError::SignedOut)?;
    let run = Run {
        db,
        client: Client::new(http, &token),
        profile,
        now,
        pause,
    };
    let result = run.whole().await;
    let state = match &result {
        Ok(report) => SyncState {
            // One cut short has not met everything: what it missed is still newer than the last that did.
            synced_at: report.error.is_none().then(|| iso_of(now)),
            moved: serde_json::to_string(report).ok(),
            last_error: report.error.clone(),
            activities: None,
        },
        Err(e) => SyncState {
            last_error: Some(e.to_string()),
            ..SyncState::default()
        },
    };
    if result == Err(ListError::SignedOut) {
        super::sign_out(db, profile).await?;
    }
    SyncRepository::new(db)
        .set_state(profile, SERVICE, &state)
        .await?;
    result
}

struct Run<'a> {
    db: &'a Db,
    client: Client<'a>,
    profile: i64,
    now: i64,
    pause: Duration,
}

/// What this PC says of the works somebody has met.
#[derive(Default)]
struct Mine {
    /// Each work's last reading.
    read: HashMap<i64, i64>,
    rated: HashMap<i64, (i64, i64)>,
    saved: HashSet<i64>,
}

/// What was synced before: a line a work, a rating, a place on the Watchlist.
#[derive(Default)]
struct Before {
    at: i64,
    links: HashMap<i64, Link>,
    ratings: HashMap<i64, i64>,
    saved: HashSet<i64>,
    /// Parts an earlier sync marked read.
    marked: HashSet<i64>,
}

impl Before {
    fn of(&self, work: i64) -> Option<Last> {
        let link = self.links.get(&work)?;
        Some(Last {
            at: secs_of_any(&link.synced_at).unwrap_or(0).max(self.at),
            halves: self.ratings.get(&work).copied(),
            saved: self.saved.contains(&work),
        })
    }
}

impl Run<'_> {
    fn works(&self) -> WorkRepository<'_> {
        WorkRepository::new(self.db)
    }

    fn repo(&self) -> SyncRepository<'_> {
        SyncRepository::new(self.db)
    }

    fn profiles(&self) -> ProfileRepository<'_> {
        ProfileRepository::new(self.db)
    }

    async fn whole(&self) -> Result<Report, ListError> {
        let mut report = Report::default();
        let who = self.client.viewer().await?;
        let lines = self.client.list(who.id).await?;
        let index = WorkIndex::new(self.works().names().await?);
        let mut lines = self.place(lines, &index, &mut report).await?;

        let mine = self.mine(&index).await?;
        let before = self.before().await?;
        let met: BTreeSet<i64> = lines
            .keys()
            .chain(mine.read.keys())
            .chain(mine.rated.keys())
            .chain(&mine.saved)
            .chain(before.links.keys())
            .copied()
            .collect();
        let met: Vec<i64> = met.into_iter().collect();
        let mut told = HashMap::new();
        for some in met.chunks(400) {
            for work in self.works().works(some).await? {
                told.insert(work.id, work);
            }
        }
        // What is read here and not on the list there: which work of AniList's it is, and how long.
        let new: Vec<i64> = met
            .iter()
            .copied()
            .filter(|id| !lines.contains_key(id))
            .collect();
        let named = self.known_there(&new, &told, &before, &mut report).await?;

        let mut stopped: Option<ListError> = None;
        for id in met {
            let Some(work) = told.get(&id) else {
                continue;
            };
            let line = lines.remove(&id);
            let Some(media) = line.as_ref().map(|l| &l.work).or_else(|| named.get(&id)) else {
                continue;
            };
            self.tell_length(work, media).await?;
            let parts = self.works().parts(self.profile, id).await?;
            let here = here(id, &parts, &mine, length(media));
            let last = before.of(id);
            let there = line.as_ref().map(|l| &l.there);
            let settled = settle(&here, there, last.as_ref(), length(media));
            if let Some(line) = &line {
                self.read_there(work, &parts, line, &before.marked, &mut report)
                    .await?;
            }
            self.take(id, &settled, there.map_or(self.now, |t| t.at), &mut report)
                .await?;
            let wants = settled.tell.is_some() || settled.forget;
            if wants && stopped.is_some() {
                report.waiting += 1;
                continue;
            }
            let entry = match self.say(media.id, line.as_ref(), &settled).await {
                Ok(entry) => entry,
                Err(ListError::SignedOut) => return Err(ListError::SignedOut),
                Err(ListError::Refused(why)) => {
                    // This one alone: the others may go.
                    report.waiting += 1;
                    report.error = Some(ListError::Refused(why).to_string());
                    continue;
                }
                Err(e) => {
                    report.waiting += 1;
                    stopped = Some(e);
                    continue;
                }
            };
            if let Some(tell) = &settled.tell {
                report.ratings_out += usize::from(tell.halves.is_some());
                report.saved_out += usize::from(tell.status == Some(Status::Planning));
                let read = tell.chapter.is_some()
                    || tell.volume.is_some()
                    || matches!(tell.status, Some(Status::Current | Status::Completed));
                report.read_out += usize::from(read);
            }
            self.keep(id, &here, &settled, entry, &before).await?;
        }
        if let Some(e) = stopped {
            report.error = Some(e.to_string());
        }
        report.unplaced = self.repo().unplaced(self.profile, SERVICE).await?.len();
        Ok(report)
    }

    // ---- which work is which ------------------------------------------------------

    /// Each line with the work here that it is of: by AniList's number, else by its names, else a new one.
    async fn place(
        &self,
        lines: Vec<Line>,
        index: &WorkIndex,
        report: &mut Report,
    ) -> Result<HashMap<i64, Line>, ListError> {
        let media = MediaRepository::new(self.db);
        let numbers: Vec<String> = lines.iter().map(|l| l.work.id.to_string()).collect();
        let known = media.items_by_external(IdSource::Anilist, &numbers).await?;
        let mut placed: HashMap<i64, Line> = HashMap::new();
        let mut rest: Vec<Line> = Vec::new();
        for line in lines {
            match known.get(&line.work.id.to_string()) {
                Some(id) if index.get(*id).is_some() => {
                    placed.entry(*id).or_insert(line);
                }
                // AniList numbers what is watched and what is read in one row, so this is not one to read.
                Some(_) => {}
                // What nothing here lists stays on their list there.
                None if line.work.is_adult == Some(true) => {}
                None => rest.push(line),
            }
        }
        while !rest.is_empty() {
            let some: Vec<Line> = rest.drain(..rest.len().min(WORKS)).collect();
            let ids: Vec<i64> = some.iter().map(|l| l.work.id).collect();
            let mut whole: HashMap<i64, Media> = self
                .client
                .works(&ids)
                .await?
                .into_iter()
                .map(|m| (m.id, m))
                .collect();
            tokio::time::sleep(self.pause).await;
            for mut line in some {
                let Some(told) = whole.remove(&line.work.id) else {
                    continue;
                };
                let Some(new) = new_work(&told) else {
                    continue;
                };
                let id = match self.ours(index, &told, &new).await? {
                    Some(id) if !placed.contains_key(&id) => {
                        media
                            .add_external_id(id, IdSource::Anilist, &told.id.to_string(), 0.9)
                            .await?;
                        id
                    }
                    _ => {
                        report.added += 1;
                        self.works().add(&[new]).await?[0]
                    }
                };
                line.work = told;
                placed.insert(id, line);
            }
        }
        Ok(placed)
    }

    /// The catalogue's own work for one of AniList's, when a name, its kind and its year agree and it has no other.
    async fn ours(
        &self,
        index: &WorkIndex,
        media: &Media,
        new: &NewWork,
    ) -> Result<Option<i64>, ListError> {
        let guess = Guess {
            names: names_of(media),
            makers: new.makers.iter().map(|m| m.name.clone()).collect(),
            year: new.year.map(i64::from),
            prose: new.form.is_prose(),
            form: Some(new.form),
        };
        let Some(id) = index.the_one(&guess) else {
            return Ok(None);
        };
        let Some(work) = self.works().work(id).await? else {
            return Ok(None);
        };
        let one = work.anilist.is_none() && same_work(&work, media);
        Ok(one.then_some(id))
    }

    /// AniList's works for those met here and not on the list there: by the number the catalogue has, else looked for.
    async fn known_there(
        &self,
        new: &[i64],
        told: &HashMap<i64, Work>,
        before: &Before,
        report: &mut Report,
    ) -> Result<HashMap<i64, Media>, ListError> {
        let repo = self.repo();
        let gone: HashMap<String, i64> = repo
            .unplaced(self.profile, SERVICE)
            .await?
            .into_iter()
            .map(|u| (u.remote_key, secs_of_any(&u.seen_at).unwrap_or(0)))
            .collect();
        let mut out = HashMap::new();
        let mut by_number: Vec<(i64, i64)> = Vec::new();
        let mut looked = 0;
        for id in new {
            let Some(work) = told.get(id) else { continue };
            // One taken off the list there, or that is no kind AniList has.
            let kind = matches!(work.form, Form::Manga | Form::Webtoon | Form::LightNovel);
            if let Some(number) = work.anilist {
                by_number.push((*id, number));
                continue;
            }
            let lately = gone
                .get(&id.to_string())
                .is_some_and(|at| self.now - at < LOOK_AGAIN * 86_400);
            if !kind || lately || looked >= LOOKED_FOR || before.links.contains_key(id) {
                continue;
            }
            looked += 1;
            let found = self
                .client
                .called(&work.title)
                .await?
                .into_iter()
                .find(|m| m.is_adult != Some(true) && same_work(work, m));
            tokio::time::sleep(self.pause).await;
            let key = id.to_string();
            match found {
                Some(media) => {
                    MediaRepository::new(self.db)
                        .add_external_id(*id, IdSource::Anilist, &media.id.to_string(), 0.9)
                        .await?;
                    repo.drop_unplaced(self.profile, SERVICE, "watch", &key)
                        .await?;
                    out.insert(*id, media);
                }
                None => {
                    let now = iso_of(self.now);
                    repo.put_unplaced(
                        self.profile,
                        SERVICE,
                        "watch",
                        &key,
                        &work.title,
                        work.year,
                        "",
                        &now,
                    )
                    .await?;
                    report.unplaced += 1;
                }
            }
        }
        for some in by_number.chunks(WORKS) {
            let numbers: Vec<i64> = some.iter().map(|(_, n)| *n).collect();
            let mut whole: HashMap<i64, Media> = self
                .client
                .works(&numbers)
                .await?
                .into_iter()
                .map(|m| (m.id, m))
                .collect();
            tokio::time::sleep(self.pause).await;
            out.extend(
                some.iter()
                    .filter_map(|(id, n)| whole.remove(n).map(|m| (*id, m))),
            );
        }
        Ok(out)
    }

    // ---- both sides ----------------------------------------------------------------

    async fn mine(&self, index: &WorkIndex) -> Result<Mine, ListError> {
        let mut mine = Mine::default();
        for (work, _, at) in self.works().read_through(self.profile).await? {
            let at = secs_of_any(&at).unwrap_or(0);
            let last = mine.read.entry(work).or_insert(at);
            *last = at.max(*last);
        }
        for (id, halves, at) in self.profiles().ratings_stored(self.profile).await? {
            if index.get(id).is_some() {
                let at = secs_of_any(&at).unwrap_or(0);
                mine.rated.insert(id, (halves, at));
            }
        }
        mine.saved = self
            .profiles()
            .to_read(self.profile)
            .await?
            .into_iter()
            .collect();
        Ok(mine)
    }

    async fn before(&self) -> Result<Before, ListError> {
        let repo = self.repo();
        let state = repo.state(self.profile, SERVICE).await?;
        let links = |kind| repo.links(self.profile, SERVICE, kind);
        // A part marked read has a link of its own, with no line there.
        let (lines, parts): (Vec<Link>, Vec<Link>) = links("watch")
            .await?
            .into_iter()
            .partition(|l| !l.remote_id.is_empty());
        Ok(Before {
            at: state
                .synced_at
                .as_deref()
                .and_then(secs_of_any)
                .unwrap_or(0),
            links: lines.into_iter().map(|l| (l.media_item_id, l)).collect(),
            marked: parts.into_iter().map(|l| l.media_item_id).collect(),
            ratings: links("rating")
                .await?
                .into_iter()
                .filter_map(|l| Some((l.media_item_id, l.remote_id.parse().ok()?)))
                .collect(),
            saved: links("watchlist")
                .await?
                .into_iter()
                .map(|l| l.media_item_id)
                .collect(),
        })
    }

    /// How long a work is, and whether it goes on, when AniList says otherwise than the catalogue.
    async fn tell_length(&self, work: &Work, media: &Media) -> Result<(), ListError> {
        let status = match media.status.as_deref() {
            Some("FINISHED") => Some("ended"),
            Some("RELEASING" | "HIATUS") => Some("continuing"),
            Some("CANCELLED") => Some("cancelled"),
            Some("NOT_YET_RELEASED") => Some("upcoming"),
            _ => None,
        };
        if work.chapters != media.chapters || work.status.as_deref() != status {
            self.works()
                .set_length(work.id, media.chapters, status)
                .await?;
        }
        Ok(())
    }

    /// What is read there is read here: its parts that are here, and where somebody is when that part is not. A part
    /// marked once and since marked unread by hand is left so.
    async fn read_there(
        &self,
        work: &Work,
        parts: &[Part],
        line: &Line,
        marked: &HashSet<i64>,
        report: &mut Report,
    ) -> Result<(), ListError> {
        let there = &line.there;
        let all = there.status.finished();
        let again = restarts(parts);
        let reached = |p: &Part| {
            let (volume, chapter) = ends(p);
            all || (!again && chapter.is_some_and(|n| n <= there.far.chapter as f64))
                || volume.is_some_and(|n| n <= there.far.volume as f64)
        };
        let mut read: Vec<i64> = parts
            .iter()
            .filter(|p| !p.finished && !marked.contains(&p.id) && reached(p))
            .map(|p| p.id)
            .collect();
        let mut last = parts.iter().rfind(|p| reached(p)).map(|p| p.id);

        // Where they are, when no part here says it.
        let said = parts.iter().any(|p| {
            let (volume, chapter) = ends(p);
            (there.far.chapter > 0 && chapter.is_some_and(|n| n >= there.far.chapter as f64))
                || (there.far.volume > 0 && volume.is_some_and(|n| n >= there.far.volume as f64))
        });
        let reading = !matches!(there.status, Status::Planning | Status::Dropped)
            && (all || there.far.chapter >= TRIED || there.far.volume >= 1);
        let alone = Numbers::default();
        let place = match there.far {
            _ if said || !reading => None,
            Far { chapter, .. } if chapter > 0 => Some((
                Numbers {
                    volume: None,
                    chapter: Some(chapter as f64),
                },
                format!("Chapter {chapter}"),
            )),
            Far { volume, .. } if volume > 0 => Some((
                Numbers {
                    volume: Some(volume as f64),
                    chapter: None,
                },
                format!("Volume {volume}"),
            )),
            _ if parts.is_empty() => Some((alone, work.title.clone())),
            _ => None,
        };
        if let Some((numbers, name)) = place {
            let id = self.works().part(work.id, numbers, &name).await?;
            if !marked.contains(&id) {
                read.push(id);
                last = Some(id);
            }
        }
        if read.is_empty() {
            return Ok(());
        }
        let at = if there.at > 0 { there.at } else { self.now };
        self.works()
            .read_elsewhere(self.profile, &read, last, &sql_of(at))
            .await?;
        report.read_in += 1;
        for part in read {
            self.link("watch", part, "", at).await?;
        }
        Ok(())
    }

    /// The rating and the Watchlist here.
    async fn take(
        &self,
        work: i64,
        settled: &Settled,
        at: i64,
        report: &mut Report,
    ) -> Result<(), ListError> {
        let profiles = self.profiles();
        if let Some(c) = settled.conflict {
            let side = if c.other_here { "here" } else { "service" };
            self.repo()
                .add_conflict(
                    self.profile,
                    SERVICE,
                    "rating",
                    work,
                    &c.kept.to_string(),
                    &c.other.to_string(),
                    &iso_of(c.other_at),
                    side,
                    &iso_of(self.now),
                )
                .await?;
            report.conflicts += 1;
        }
        match settled.rate {
            Some(Some(halves)) => {
                profiles
                    .rate_at(self.profile, work, halves, &iso_of(at), &iso_of(self.now))
                    .await?;
                report.ratings_in += 1;
            }
            Some(None) => {
                profiles.rate(self.profile, work, None).await?;
                report.ratings_in += 1;
            }
            None => {}
        }
        match settled.save {
            Some(true) => {
                profiles
                    .add_to_watchlist_at(self.profile, work, &sql_of(at))
                    .await?;
                report.saved_in += 1;
            }
            Some(false) => {
                profiles.remove_from_watchlist(self.profile, work).await?;
                report.saved_in += 1;
            }
            None => {}
        }
        Ok(())
    }

    /// Say it there. Returns the line as it is now: its number, when it changed, and its state; `None` for no line.
    async fn say(
        &self,
        media: i64,
        line: Option<&Line>,
        settled: &Settled,
    ) -> Result<Option<(i64, i64, Status)>, ListError> {
        let now = |l: &Line| Some((l.id, l.there.at, l.there.status));
        if settled.forget {
            if let Some(line) = line {
                self.client.forget(line.id).await?;
                tokio::time::sleep(self.pause).await;
            }
            return Ok(None);
        }
        match &settled.tell {
            None => Ok(line.and_then(now)),
            Some(tell) => {
                let line = self.client.tell(media, tell).await?;
                tokio::time::sleep(self.pause).await;
                Ok(now(&line))
            }
        }
    }

    /// Remember what the two now agree on.
    async fn keep(
        &self,
        work: i64,
        here: &Here,
        settled: &Settled,
        entry: Option<(i64, i64, Status)>,
        before: &Before,
    ) -> Result<(), ListError> {
        let repo = self.repo();
        let Some((line, at, status)) = entry else {
            // Gone from there. That it was is remembered, unless it was gone from here first.
            if settled.forget {
                repo.unlink(self.profile, SERVICE, "watch", work, "")
                    .await?;
            }
            if before.saved.contains(&work) {
                repo.unlink(self.profile, SERVICE, "watchlist", work, "")
                    .await?;
            }
            return Ok(());
        };
        let known = before.links.get(&work).is_some_and(|l| {
            l.remote_id == line.to_string() && l.remote_at.as_deref() == Some(&iso_of(at))
        });
        if !known {
            self.link("watch", work, &line.to_string(), at).await?;
        }
        let halves = settled.rate.unwrap_or(here.halves);
        if halves != before.ratings.get(&work).copied() {
            match halves {
                Some(halves) => self.link("rating", work, &halves.to_string(), at).await?,
                None => {
                    repo.unlink(self.profile, SERVICE, "rating", work, "")
                        .await?;
                }
            }
        }
        let saved = settled.save.unwrap_or(here.saved) && status == Status::Planning;
        match (saved, before.saved.contains(&work)) {
            (true, false) => self.link("watchlist", work, "", at).await?,
            (false, true) => {
                repo.unlink(self.profile, SERVICE, "watchlist", work, "")
                    .await?;
            }
            _ => {}
        }
        Ok(())
    }

    async fn link(&self, kind: &str, item: i64, line: &str, at: i64) -> Result<(), ListError> {
        let (at, now) = (iso_of(at), iso_of(self.now));
        Ok(self
            .repo()
            .link(self.profile, SERVICE, kind, item, "", line, Some(&at), &now)
            .await?)
    }
}

// ---- a work's parts, as AniList counts --------------------------------------------

/// The last volume and chapter in a part. "Volumes 1–3" is numbered by its first and read to its last.
fn ends(part: &Part) -> (Option<f64>, Option<f64>) {
    let to = part
        .name
        .strip_prefix("Volumes ")
        .or_else(|| part.name.strip_prefix("Chapters "))
        .and_then(|span| span.split(':').next()?.split_once('–'))
        .and_then(|(_, to)| to.trim().parse::<f64>().ok());
    let Numbers { volume, chapter } = part.numbers;
    match chapter {
        Some(n) => (volume, Some(to.map_or(n, |to| to.max(n)))),
        None => (volume.map(|n| to.map_or(n, |to| to.max(n))), None),
    }
}

/// Whether each volume counts its chapters from one, as comics do. AniList counts them through.
fn restarts(parts: &[Part]) -> bool {
    let mut seen: HashMap<u64, Option<u64>> = HashMap::new();
    parts.iter().any(|p| {
        let Some(chapter) = p.numbers.chapter else {
            return false;
        };
        let volume = p.numbers.volume.map(f64::to_bits);
        *seen.entry(chapter.to_bits()).or_insert(volume) != volume
    })
}

fn here(work: i64, parts: &[Part], mine: &Mine, length: Length) -> Here {
    let again = restarts(parts);
    let mut far = Far::NOWHERE;
    for part in parts.iter().filter(|p| p.finished) {
        match ends(part) {
            (_, Some(chapter)) if !again => far.chapter = far.chapter.max(chapter as i64),
            (Some(volume), None) => far.volume = far.volume.max(volume as i64),
            _ => {}
        }
    }
    let alone = matches!(parts, [only] if only.finished && only.numbers == Numbers::default());
    Here {
        far,
        whole: alone || length.read_by(far),
        read_at: mine.read.get(&work).copied(),
        saved: mine.saved.contains(&work),
        halves: mine.rated.get(&work).map(|r| r.0),
        rated_at: mine.rated.get(&work).map(|r| r.1),
    }
}

/// How long it is in all: nobody knows of one that goes on.
fn length(media: &Media) -> Length {
    match media.status.as_deref() {
        Some("FINISHED" | "CANCELLED") => Length {
            chapters: media.chapters,
            volumes: media.volumes,
        },
        _ => Length::default(),
    }
}

// ---- a work, as AniList tells of it -------------------------------------------------

fn names_of(media: &Media) -> Vec<String> {
    let titles = media.title.clone().unwrap_or_default();
    [titles.english, titles.romaji, titles.native]
        .into_iter()
        .flatten()
        .chain(media.synonyms.clone().unwrap_or_default())
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .collect()
}

/// Who wrote it and who drew it; not who translated or edited it.
fn makers_of(media: &Media) -> Vec<Maker> {
    let hands = media.staff.iter().flat_map(|s| &s.edges);
    hands
        .filter_map(|hand| {
            let role = hand.role.as_deref()?;
            let role = role.split(" (").next().unwrap_or(role);
            let wrote = matches!(
                role,
                "Story & Art" | "Story" | "Original Story" | "Original Creator"
            );
            let drew = matches!(role, "Art" | "Illustration");
            (wrote || drew).then_some(())?;
            Some(Maker {
                person_id: None,
                name: hand.node.name.full.clone()?,
                drew,
            })
        })
        .collect()
}

fn form_of(media: &Media) -> Form {
    match (media.format.as_deref(), media.country_of_origin.as_deref()) {
        (Some("NOVEL"), _) => Form::LightNovel,
        (_, Some("KR" | "CN")) => Form::Webtoon,
        _ => Form::Manga,
    }
}

/// One the catalogue does not have. `None` when it has no name.
fn new_work(media: &Media) -> Option<NewWork> {
    let titles = media.title.clone().unwrap_or_default();
    let title = names_of(media).into_iter().next()?;
    let mut names: Vec<(TitleVariant, String)> = Vec::new();
    let also = media.synonyms.iter().flatten().take(8).cloned();
    let all = [
        (TitleVariant::Romaji, titles.romaji),
        (TitleVariant::Native, titles.native),
    ]
    .into_iter()
    .filter_map(|(kind, name)| Some((kind, name?)))
    .chain(also.map(|name| (TitleVariant::Alternative, name)));
    for (kind, name) in all {
        let same = |other: &str| other.to_lowercase() == name.to_lowercase();
        if !name.trim().is_empty() && !same(&title) && !names.iter().any(|(_, n)| same(n)) {
            names.push((kind, name));
        }
    }
    let said: Vec<String> = media
        .genres
        .iter()
        .flatten()
        .map(|g| g.replace("Sci-Fi", "science fiction"))
        .collect();
    let language = match media.country_of_origin.as_deref() {
        Some("JP") => Some("ja"),
        Some("KR") => Some("ko"),
        Some("CN" | "TW") => Some("zh"),
        _ => None,
    };
    Some(NewWork {
        names,
        makers: makers_of(media),
        genres: genres(&said),
        year: media
            .start_date
            .as_ref()
            .and_then(|d| d.year)
            .and_then(|y| i32::try_from(y).ok()),
        volumes: media.volumes,
        language: language.map(str::to_owned),
        anilist: Some(media.id),
        synopsis: media.description.as_deref().and_then(plain_text),
        ..NewWork::named(form_of(media), &title)
    })
}

/// Whether a work here and one of AniList's are the same: called the same, words or pictures both, and begun within a
/// year of each other, or by the same hand where a year is missing.
fn same_work(work: &Work, media: &Media) -> bool {
    let theirs: HashSet<String> = names_of(media).iter().map(|n| plain(n)).collect();
    if work.form.is_prose() != form_of(media).is_prose() || !theirs.contains(&plain(&work.title)) {
        return false;
    }
    let began = media.start_date.as_ref().and_then(|d| d.year);
    match (work.year, began) {
        (Some(a), Some(b)) => (a - b).abs() <= 1,
        _ => makers_of(media)
            .iter()
            .any(|m| work.makers.iter().any(|w| same_person(&m.name, &w.name))),
    }
}
