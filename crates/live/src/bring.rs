//! Bringing a person's channels in: their list, its guide, and which of the catalogue's titles are on. Read when added,
//! and again in the background when it is getting old. What could be read before stays when a new reading fails.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use sinephile_persistence::repositories::episodes::EpisodeRepository;
use sinephile_persistence::repositories::live::{
    ListedChannel, LiveProgramme, LiveRepository, LiveSource, NewLiveSource,
};
use sinephile_persistence::repositories::{MediaRepository, SearchRepository};
use sinephile_persistence::{secrets, Db, DbError, IdSource};
use url::Url;

use crate::fetch::{self, Trouble};
use crate::guide::{Known, Matcher, Matches};
use crate::m3u::{self, Entry};
use crate::plays::{self, Play, Plays};
use crate::xmltv::{self, Days, GuideError};
use crate::xtream::{self, Account, Refused};
use crate::{names, titles};

/// A list and its guide are read again after this long, in seconds. A guide covers days, and a list changes weekly.
pub const OLD: i64 = 6 * 3600;
/// What of a guide is kept: what has just been on, as many days more as the service keeps of a channel (seven at most),
/// and the next few days.
const BACK: i64 = 6 * 3600;
const BACK_MOST: i64 = 7 * 86_400;
const AHEAD: i64 = 4 * 86_400;
/// A list may name several guides; more than this many is a mistake in it.
const GUIDES: usize = 4;
/// How many programmes go into the database at a time, so nothing else waits long for it.
const AT_A_TIME: usize = 1_000;

/// An address in the clear, or wrapped for this Windows account.
type Kept = (Option<String>, Option<Vec<u8>>);

/// Where a source is, as the person gave it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Where {
    Address {
        address: String,
    },
    File {
        path: PathBuf,
    },
    Account {
        server: String,
        user: String,
        password: String,
    },
}

/// Never what is in it, wherever it is printed.
impl std::fmt::Debug for Where {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Address { address } => write!(f, "Address({})", plays::host(address)),
            Self::File { .. } => write!(f, "File"),
            Self::Account { server, .. } => write!(f, "Account({})", plays::host(server)),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BringError {
    #[error(transparent)]
    Fetch(#[from] Trouble),
    #[error(transparent)]
    List(#[from] m3u::Unreadable),
    #[error(transparent)]
    Service(#[from] Refused),
    #[error(transparent)]
    Guide(#[from] GuideError),
    #[error("the file could not be read: {0}")]
    File(String),
    #[error("Windows would not keep the address safely, so it was not kept")]
    NotWrapped,
    #[error("it was added on another PC or by another Windows account: enter it again")]
    Elsewhere,
    #[error(transparent)]
    Db(#[from] DbError),
}

impl Where {
    /// From what a person typed. The whole address of a playlist a service gave, with the sign-in in it, is a sign-in:
    /// the service then also says how many streams it allows and when the subscription ends. A file's path is the file,
    /// with the quotes that Windows' "Copy as path" puts round it.
    pub fn typed(address: &str) -> Result<Self, BringError> {
        let address = address.trim();
        let path = address.trim_matches('"');
        if matches!(path.as_bytes(), [d, b':', b'\\' | b'/', _, ..] if d.is_ascii_alphabetic()) {
            return Ok(Self::File { path: path.into() });
        }
        let whole = if address.contains("://") {
            address.to_owned()
        } else {
            format!("http://{address}")
        };
        let url = Url::parse(&whole).map_err(|_| Refused::Address)?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Refused::Address.into());
        }
        Ok(Self::Address { address: whole })
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Address { .. } => "address",
            Self::File { .. } => "file",
            Self::Account { .. } => "account",
        }
    }

    /// As it is kept: in the clear when it gives nobody away, else wrapped.
    pub fn kept(&self) -> Result<Kept, BringError> {
        match self {
            Self::File { path } => Ok((Some(path.to_string_lossy().into_owned()), None)),
            Self::Address { address } if !plays::gives_away(address) => {
                Ok((Some(address.clone()), None))
            }
            _ => {
                let text = serde_json::to_string(self).map_err(|_| BringError::NotWrapped)?;
                let wrapped = secrets::wrap(&text).ok_or(BringError::NotWrapped)?;
                Ok((None, Some(wrapped)))
            }
        }
    }

    /// Back from how it was kept. `Elsewhere` when this Windows account cannot unwrap it.
    pub fn of(source: &LiveSource) -> Result<Self, BringError> {
        if let Some(secret) = &source.secret {
            let text = secrets::unwrap(secret).ok_or(BringError::Elsewhere)?;
            return serde_json::from_str(&text).map_err(|_| BringError::Elsewhere);
        }
        let address = source.address.clone().ok_or(BringError::Elsewhere)?;
        Ok(match source.kind.as_str() {
            "file" => Self::File {
                path: address.into(),
            },
            _ => Self::Address { address },
        })
    }

    /// The address of a source's guide, when the person gave one.
    pub fn guide(source: &LiveSource) -> Result<Option<String>, BringError> {
        match &source.guide_secret {
            Some(secret) => secrets::unwrap(secret)
                .map(Some)
                .ok_or(BringError::Elsewhere),
            None => Ok(source.guide.clone()),
        }
    }

    /// A name for it until the person gives one: the service's own address, or the file's name.
    pub fn name(&self) -> String {
        match self {
            Self::Address { address } => plays::host(address),
            Self::Account { server, .. } if server.contains("://") => plays::host(server),
            Self::Account { server, .. } => {
                server.split([':', '/']).next().unwrap_or(server).to_owned()
            }
            Self::File { path } => path
                .file_stem()
                .map_or("Channels".into(), |s| s.to_string_lossy().into_owned()),
        }
    }

    fn account(&self) -> Result<Option<Account>, BringError> {
        match self {
            Self::Account {
                server,
                user,
                password,
            } => Ok(Some(Account::new(server, user, password)?)),
            _ => Ok(None),
        }
    }
}

/// A list, read.
#[derive(Debug, Default)]
pub struct Read {
    pub channels: Vec<Entry>,
    pub guides: Vec<String>,
    pub films: usize,
    pub unusable: usize,
    pub at_once: Option<i64>,
    pub ends: Option<i64>,
    /// The ids a service knows its channels by, in the same order. None for a list, which has names only.
    ids: Option<Vec<String>>,
}

/// Read a list where it is. Nothing is kept yet, so a wrong address is found before it is added.
pub async fn read(client: &Client, place: &Where) -> Result<Read, BringError> {
    if let Some(account) = place.account()? {
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        let standing = xtream::standing(&text(
            fetch::list(client, &account.standing_address()).await?,
        ))?;
        let groups = text(fetch::list(client, &account.groups_address()).await?);
        let channels = text(fetch::list(client, &account.channels_address()).await?);
        let mut channels = xtream::channels(&groups, &channels)?;
        if channels.is_empty() {
            return Err(m3u::Unreadable::Empty.into());
        }
        let ids: Vec<String> = channels.iter().map(|c| c.address.clone()).collect();
        for c in &mut channels {
            c.address = account.stream_address(&c.address);
        }
        return Ok(Read {
            channels,
            guides: vec![account.guide_address()],
            at_once: standing.at_once.map(i64::from),
            ends: standing.ends,
            ids: Some(ids),
            ..Read::default()
        });
    }
    let (bytes, own) = match place {
        Where::File { path } => {
            let read = tokio::fs::read(path).await;
            (
                read.map_err(|e| BringError::File(e.kind().to_string()))?,
                None,
            )
        }
        Where::Address { address } => (
            fetch::list(client, address).await?,
            Url::parse(address).ok(),
        ),
        Where::Account { .. } => return Err(BringError::Elsewhere),
    };
    let list = tokio::task::spawn_blocking(move || m3u::read(&m3u::text_of(&bytes), own.as_ref()))
        .await
        .map_err(|e| BringError::File(e.to_string()))??;
    if list.channels.is_empty() {
        return Err(m3u::Unreadable::Empty.into());
    }
    Ok(Read {
        channels: list.channels,
        guides: list.guides,
        films: list.films,
        unusable: list.unusable,
        ..Read::default()
    })
}

/// A guide's address as it is kept: some have the sign-in in them too.
pub fn guide_kept(address: Option<&str>) -> Result<Kept, BringError> {
    let typed = address.map(|a| a.trim().trim_matches('"'));
    match typed.filter(|a| !a.is_empty()) {
        Some(a) if plays::gives_away(a) => {
            let wrapped = secrets::wrap(a).ok_or(BringError::NotWrapped)?;
            Ok((None, Some(wrapped)))
        }
        clear => Ok((clear.map(str::to_owned), None)),
    }
}

/// Add a source that has just been read. Its id.
pub async fn add(
    db: &Db,
    place: &Where,
    name: &str,
    guide: Option<&str>,
    read: Read,
    now: i64,
) -> Result<i64, BringError> {
    let (address, secret) = place.kept()?;
    let (guide, guide_secret) = guide_kept(guide)?;
    let own = place.name();
    let id = LiveRepository::new(db)
        .add_source(&NewLiveSource {
            kind: place.kind(),
            name: Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or(&own),
            address: address.as_deref(),
            secret: secret.as_deref(),
            guide: guide.as_deref(),
            guide_secret: guide_secret.as_deref(),
        })
        .await?;
    match keep(db, id, read, now).await {
        Ok(()) => Ok(id),
        Err(e) => {
            // Half added is not added.
            LiveRepository::new(db).remove_source(id).await?;
            Err(e)
        }
    }
}

/// Put a reading in place of the last.
pub async fn keep(db: &Db, source_id: i64, read: Read, now: i64) -> Result<(), BringError> {
    let known = plays::known_by(&read.channels, read.ids.as_deref());
    let mut kept = Plays {
        guides: read.guides,
        ..Plays::default()
    };
    let mut listed = Vec::with_capacity(read.channels.len());
    for (c, known_by) in read.channels.into_iter().zip(known) {
        let (name, picture) = names::shown(&c.name);
        listed.push(ListedChannel {
            known_by: known_by.clone(),
            number: c.number.map(i64::from),
            name,
            picture: picture.map(str::to_owned),
            category: c.group,
            country: c.country,
            language: c.language,
            logo: c.logo,
            given_id: c.guide_id,
            kept_days: c.catchup.as_ref().map_or(0, |k| i64::from(k.days)),
        });
        let play = Play {
            address: c.address,
            user_agent: c.user_agent,
            referrer: c.referrer,
            catchup: c.catchup,
        };
        kept.channels.insert(known_by, play);
    }
    let wrapped = secrets::wrap(&kept.to_text()).ok_or(BringError::NotWrapped)?;
    let repo = LiveRepository::new(db);
    repo.replace_channels(source_id, &listed, &wrapped, now)
        .await?;
    repo.set_standing(source_id, read.at_once, read.ends)
        .await?;
    Ok(())
}

/// Where a source's channels play from, and its guides.
pub async fn plays(db: &Db, source_id: i64) -> Result<Plays, BringError> {
    let wrapped = LiveRepository::new(db)
        .plays(source_id)
        .await?
        .ok_or(BringError::Elsewhere)?;
    let text = secrets::unwrap(&wrapped).ok_or(BringError::Elsewhere)?;
    Plays::from_text(&text).ok_or(BringError::Elsewhere)
}

/// What a source's guide was found to say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Said {
    pub channels: usize,
    pub programmes: usize,
}

/// Read a source's guide, which may be several, into the database. `dir` is where it is put while it is read.
pub async fn guide(
    db: &Db,
    client: &Client,
    source: &LiveSource,
    dir: &Path,
    now: i64,
) -> Result<Said, BringError> {
    let named = plays(db, source.id).await?.guides;
    let guides = Where::guide(source)?.map_or(named, |own| vec![own]);
    let repo = LiveRepository::new(db);
    let known: Vec<Known> = repo
        .to_match(source.id)
        .await?
        .into_iter()
        .map(|c| Known {
            id: c.id,
            name: c.name,
            guide_id: c.given_id,
            country: c.country,
            back: BACK.max((c.kept_days * 86_400).min(BACK_MOST)),
        })
        .collect();
    let mut found = Matches::default();
    let mut starts: HashMap<String, HashSet<i64>> = HashMap::new();
    let mut trouble = None;
    let _ = std::fs::create_dir_all(dir);
    for (n, address) in guides.iter().take(GUIDES).enumerate() {
        let local = Path::new(address);
        let fetched = dir.join(format!("guide-{}-{n}", source.id));
        let file = if local.is_absolute() {
            local.to_path_buf()
        } else {
            if let Err(e) = fetch::guide(client, address, &fetched).await {
                trouble = Some(BringError::from(e));
                let _ = std::fs::remove_file(&fetched);
                continue;
            }
            fetched.clone()
        };
        let read = one_guide(db, source.id, &file, &known, now, &mut found, &mut starts).await;
        let _ = std::fs::remove_file(&fetched);
        if let Err(e) = read {
            trouble = Some(e);
        }
    }
    let pairs = found.pairs();
    let used: HashSet<&String> = pairs.iter().map(|(_, g)| g).collect();
    starts.retain(|id, _| used.contains(id));
    // Every guide failing leaves what was read before; one that could be read is better than none.
    match trouble {
        Some(e) if starts.is_empty() => return Err(e),
        _ => {}
    }
    let said = Said {
        channels: pairs.len(),
        programmes: starts.values().map(HashSet::len).sum(),
    };
    repo.finish_guide(source.id, &pairs, &starts, now - BACK_MOST, now)
        .await?;
    Ok(said)
}

/// One guide, read from its file on a thread of its own while what it says is written here.
async fn one_guide(
    db: &Db,
    source_id: i64,
    file: &Path,
    known: &[Known],
    now: i64,
    found: &mut Matches,
    starts: &mut HashMap<String, HashSet<i64>>,
) -> Result<(), BringError> {
    enum Part {
        Channel(String, Vec<(i64, crate::guide::By)>),
        Programmes(Vec<LiveProgramme>),
    }
    let (tell, mut told) = tokio::sync::mpsc::channel::<Part>(4);
    let (file, matcher) = (file.to_path_buf(), Matcher::new(known));
    let back: HashMap<i64, i64> = known.iter().map(|k| (k.id, k.back)).collect();
    let reading = tokio::task::spawn_blocking(move || -> Result<(), GuideError> {
        let open =
            std::fs::File::open(&file).map_err(|e| GuideError::Read(e.kind().to_string()))?;
        let days = Days {
            from: now - back.values().copied().max().unwrap_or(BACK),
            until: now + AHEAD,
        };
        // From when each of the guide's channels is kept: a service keeps some for a week and most not at all.
        let since = std::cell::RefCell::new(HashMap::<String, i64>::new());
        let mut some: Vec<LiveProgramme> = Vec::with_capacity(AT_A_TIME);
        let read = xmltv::read(
            open,
            days,
            |channel| {
                let is = matcher.of(&channel);
                let wanted = !is.is_empty();
                let most = is.iter().filter_map(|(id, _)| back.get(id)).max();
                since
                    .borrow_mut()
                    .insert(channel.id.clone(), now - most.unwrap_or(&BACK));
                wanted && tell.blocking_send(Part::Channel(channel.id, is)).is_ok()
            },
            |p| {
                if p.stop != 0 && since.borrow().get(&p.channel).is_some_and(|s| p.stop <= *s) {
                    return;
                }
                some.push(LiveProgramme {
                    guide_id: p.channel,
                    start: p.start,
                    stop: p.stop,
                    title: p.title,
                    subtitle: p.subtitle,
                    about: p.about,
                    category: p.category,
                    year: p.year.map(i64::from),
                    season: p.season.map(i64::from),
                    episode: p.episode.map(i64::from),
                    new: p.new,
                    media_item_id: None,
                });
                if some.len() == AT_A_TIME {
                    let _ = tell.blocking_send(Part::Programmes(std::mem::take(&mut some)));
                }
            },
        );
        let _ = tell.blocking_send(Part::Programmes(some));
        read.map(|_| ())
    });
    let repo = LiveRepository::new(db);
    while let Some(part) = told.recv().await {
        match part {
            Part::Channel(id, is) => found.add(&id, &is),
            Part::Programmes(some) => {
                repo.add_programmes(source_id, &some).await?;
                for p in some {
                    starts.entry(p.guide_id).or_default().insert(p.start);
                }
            }
        }
    }
    reading
        .await
        .map_err(|e| GuideError::Read(e.to_string()))??;
    Ok(())
}

/// Find the guide's films and shows in the catalogue. How many names were found.
pub async fn place(db: &Db, now: i64) -> Result<usize, DbError> {
    let repo = LiveRepository::new(db);
    let (search, media) = (SearchRepository::new(db), MediaRepository::new(db));
    let mut found = Vec::new();
    for u in repo.unplaced(now).await? {
        let (title, year) = titles::cleaned(&u.title);
        let named = titles::Named {
            title,
            year: u.year.or(year),
            category: u.category,
            episodic: u.episodic,
            seconds: u.seconds,
        };
        let Some(sort) = titles::sort(&named) else {
            continue;
        };
        let hits = search.exact_title(&named.title, 20).await?;
        if hits.is_empty() {
            continue;
        }
        let ids: Vec<i64> = hits.iter().map(|h| h.media_item_id).collect();
        let votes = media.votes_of(&ids).await?;
        let candidates: Vec<titles::Candidate> = hits
            .iter()
            .filter(|h| h.kind != "episode")
            .map(|h| titles::Candidate {
                id: h.media_item_id,
                year: h.year,
                show: h.kind.contains("series"),
                votes: votes.get(&h.media_item_id).copied().unwrap_or(0),
            })
            .collect();
        if let Some(id) = titles::choose(&named, sort, &candidates) {
            found.push((u.title, u.year, id));
        }
    }
    repo.place(&found).await?;
    Ok(found.len())
}

/// The title a programme is: the film, or the episode of a show it says it is. None for a show that does not say which:
/// a whole show is nothing to have watched.
pub async fn title_of(db: &Db, p: &LiveProgramme) -> Result<Option<i64>, DbError> {
    let Some(id) = p.media_item_id else {
        return Ok(None);
    };
    let item = MediaRepository::new(db).by_id(id).await?;
    if item.is_some_and(|m| m.kind.is_film()) {
        return Ok(Some(id));
    }
    match (p.season, p.episode) {
        (Some(season), Some(episode)) => {
            let episodes = EpisodeRepository::new(db);
            let found = episodes.resolve_seasonal(id, IdSource::Imdb, season, episode);
            Ok(found.await?.map(|e| e.episode_id))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::tests::{service, Says};
    use sinephile_persistence::repositories::live::{ChannelsAsked, LiveChannel};
    use sinephile_persistence::{MediaKind, NewMediaItem};

    /// Noon on 2 January 2027, UTC.
    const NOW: i64 = 1_798_891_200;

    /// A moment as XMLTV writes it, `hours` from now.
    fn at(hours: i64) -> String {
        let t = time::OffsetDateTime::from_unix_timestamp(NOW + hours * 3600).expect("a time");
        let (y, mo, d) = (t.year(), t.month() as u8, t.day());
        format!("{y}{mo:02}{d:02}{:02}0000 +0000", t.hour())
    }

    fn programme(channel: &str, from: i64, to: i64, inside: &str) -> String {
        format!(
            "<programme start=\"{}\" stop=\"{}\" channel=\"{channel}\">{inside}</programme>",
            at(from),
            at(to)
        )
    }

    #[test]
    fn a_files_path_typed_or_pasted_is_the_file() {
        for typed in [r"C:\TV\mine.m3u", r#" "C:\TV\mine.m3u" "#, "c:/TV/mine.m3u"] {
            let place = Where::typed(typed).expect(typed);
            assert!(matches!(place, Where::File { .. }), "{typed}");
            assert_eq!(place.name(), "mine");
        }
        let address = Where::typed("tv.example/mine.m3u").expect("an address");
        assert!(matches!(address, Where::Address { .. }));
        let guide = guide_kept(Some(r#""C:\TV\guide.xml""#)).expect("kept");
        assert_eq!(guide.0.as_deref(), Some(r"C:\TV\guide.xml"));
    }

    async fn channels(db: &Db) -> Vec<LiveChannel> {
        let asked = ChannelsAsked::default();
        let found = LiveRepository::new(db).channels(&asked, 0, 10_000).await;
        found.expect("the channels").1
    }

    async fn only(db: &Db) -> LiveSource {
        let sources = LiveRepository::new(db).sources().await.expect("sources");
        sources.into_iter().next().expect("one")
    }

    async fn on(db: &Db, source: i64, guide: &str) -> Vec<LiveProgramme> {
        let from = NOW - 30 * 86_400;
        let found = LiveRepository::new(db)
            .programmes(source, &[guide.to_owned()], from, NOW + 30 * 86_400)
            .await;
        found.expect("programmes")
    }

    #[tokio::test]
    async fn a_list_is_added_with_the_guide_it_names_and_its_sign_in_is_not_written_down() {
        let guide = format!(
            "<tv><channel id=\"one.uk\"><display-name>Channel One</display-name></channel>\
             <channel id=\"nobody\"><display-name>Not ours</display-name></channel>{}{}{}</tv>",
            programme("one.uk", 0, 1, "<title>The News</title>"),
            programme(
                "one.uk",
                1,
                3,
                "<title>Test Film</title><date>1922</date><category>Film</category>"
            ),
            programme("nobody", 0, 1, "<title>Nothing</title>"),
        );
        let s = service(vec![
            ("/guide.xml?user=me&password=hunter2", Says::Bytes(guide.into_bytes())),
            (
                "/get?user=me&password=hunter2",
                Says::Text(
                    "#EXTM3U url-tvg=\"guide.xml?user=me&password=hunter2\"\n\
                     #EXTINF:-1 tvg-id=\"one.uk\" group-title=\"General\",Channel One HD\n/live/me/hunter2/1.ts\n\
                     #EXTINF:-1 group-title=\"General\",Channel Two\n/live/me/hunter2/2.ts\n",
                ),
            ),
        ]);
        let db = Db::in_memory().await.expect("open");
        let (client, dir) = (fetch::client(), tempfile::tempdir().expect("a folder"));
        let place =
            Where::typed(&format!("{}/get?user=me&password=hunter2", s.at)).expect("an address");
        let list = read(&client, &place).await.expect("read");
        let id = add(&db, &place, " ", None, list, NOW).await.expect("added");

        let source = only(&db).await;
        assert_eq!((source.name.as_str(), source.channels), ("127.0.0.1", 2));
        assert_eq!(source.address, None);
        let written = format!("{source:?}{:?}", channels(&db).await);
        assert!(!written.contains("hunter2") && !format!("{place:?}").contains("hunter2"));
        assert_eq!(Where::of(&source).expect("back"), place);
        let kept = plays(&db, id).await.expect("where they play from");
        assert!(kept
            .channels
            .values()
            .any(|p| p.address.ends_with("/live/me/hunter2/1.ts")));

        let said = guide_of(&db, &client, &source, dir.path())
            .await
            .expect("the guide");
        assert_eq!((said.channels, said.programmes), (1, 2));
        let shown = on(&db, id, "one.uk").await;
        assert_eq!(shown[1].title, "Test Film");
        assert_eq!(
            (shown[1].start, shown[1].stop),
            (NOW + 3600, NOW + 3 * 3600)
        );
        assert!(std::fs::read_dir(dir.path())
            .expect("the folder")
            .next()
            .is_none());
    }

    async fn guide_of(
        db: &Db,
        client: &Client,
        source: &LiveSource,
        dir: &Path,
    ) -> Result<Said, BringError> {
        guide(db, client, source, dir, NOW).await
    }

    #[tokio::test]
    async fn a_service_is_signed_in_to_and_says_what_it_allows() {
        const ASK: &str = "/player_api.php?username=me&password=hunter2";
        let s = service(vec![
            (
                ASK,
                Says::Text(
                    r#"{"user_info":{"auth":1,"status":"Active","max_connections":"1","exp_date":"1800000000"}}"#,
                ),
            ),
            (
                "/player_api.php?username=me&password=hunter2&action=get_live_categories",
                Says::Text(r#"[{"category_id":"5","category_name":"News"}]"#),
            ),
            (
                "/player_api.php?username=me&password=hunter2&action=get_live_streams",
                Says::Text(
                    r#"[{"num":4,"name":"One","stream_id":77,"category_id":"5","tv_archive":1,"tv_archive_duration":"3"}]"#,
                ),
            ),
        ]);
        let db = Db::in_memory().await.expect("open");
        let place = Where::Account {
            server: s.at.clone(),
            user: "me".into(),
            password: "hunter2".into(),
        };
        let list = read(&fetch::client(), &place).await.expect("read");
        add(&db, &place, "Mine", None, list, NOW)
            .await
            .expect("added");
        let source = only(&db).await;
        assert_eq!(
            (source.at_once, source.ends),
            (Some(1), Some(1_800_000_000))
        );
        let one = &channels(&db).await[0];
        assert_eq!(
            (one.number, one.category.as_deref(), one.kept_days),
            (Some(4), Some("News"), 3)
        );

        let wrong = Where::Account {
            server: s.at.clone(),
            user: "me".into(),
            password: "wrong".into(),
        };
        let refused = read(&fetch::client(), &wrong)
            .await
            .expect_err("refused")
            .to_string();
        assert!(!refused.contains("wrong"), "{refused}");
    }

    #[tokio::test]
    async fn what_cannot_be_read_again_leaves_what_was() {
        let s = service(vec![
            (
                "/list.m3u",
                Says::Text("#EXTM3U\n#EXTINF:-1 tvg-id=\"a\",One\nhttp://tv.example/1.ts\n"),
            ),
            ("/empty.m3u", Says::Text("<html>Sorry</html>")),
        ]);
        let db = Db::in_memory().await.expect("open");
        let (client, dir) = (fetch::client(), tempfile::tempdir().expect("a folder"));
        for path in ["/empty.m3u", "/missing.m3u"] {
            let place = Where::typed(&format!("{}{path}", s.at)).expect("an address");
            assert!(read(&client, &place).await.is_err(), "{path}");
        }
        let place = Where::typed(&format!("{}/list.m3u", s.at)).expect("an address");
        let list = read(&client, &place).await.expect("read");
        let there = dir.path().join("there.xml");
        let one = |title: &str| {
            format!(
                "<tv>{}</tv>",
                programme("a", 0, 1, &format!("<title>{title}</title>"))
            )
        };
        std::fs::write(&there, one("Kept")).expect("written");
        let id = add(
            &db,
            &place,
            "Mine",
            Some(&there.to_string_lossy()),
            list,
            NOW,
        )
        .await
        .expect("added");
        let source = only(&db).await;
        let cache = dir.path().join("cache");
        guide(&db, &client, &source, &cache, NOW)
            .await
            .expect("a guide on this PC");
        assert_eq!(on(&db, id, "a").await[0].title, "Kept");
        assert!(
            there.exists(),
            "a person's own file is not the app's to delete"
        );

        std::fs::remove_file(&there).expect("gone");
        assert!(guide(&db, &client, &source, &cache, NOW).await.is_err());
        assert_eq!(on(&db, id, "a").await[0].title, "Kept");
    }

    #[tokio::test]
    async fn the_past_is_kept_where_the_service_keeps_it() {
        let s = service(vec![(
            "/list.m3u",
            Says::Text(
                "#EXTM3U\n#EXTINF:-1 tvg-id=\"kept\" catchup=\"default\" catchup-days=\"3\" catchup-source=\"http://tv.example/{utc}\",Kept\n\
                 http://tv.example/1.ts\n#EXTINF:-1 tvg-id=\"not\",Not\nhttp://tv.example/2.ts\n",
            ),
        )]);
        let db = Db::in_memory().await.expect("open");
        let (client, dir) = (fetch::client(), tempfile::tempdir().expect("a folder"));
        let days = |channel: &str| -> String {
            let all =
                (-10..=10).map(|d| programme(channel, d * 24, d * 24 + 1, "<title>Daily</title>"));
            all.collect()
        };
        let file = dir.path().join("guide.xml");
        std::fs::write(&file, format!("<tv>{}{}</tv>", days("kept"), days("not")))
            .expect("written");
        let place = Where::typed(&format!("{}/list.m3u", s.at)).expect("an address");
        let list = read(&client, &place).await.expect("read");
        let id = add(
            &db,
            &place,
            "Mine",
            Some(&file.to_string_lossy()),
            list,
            NOW,
        )
        .await
        .expect("added");
        guide(&db, &client, &only(&db).await, dir.path(), NOW)
            .await
            .expect("the guide");
        let first = |shown: Vec<LiveProgramme>| (shown[0].start - NOW) / 86_400;
        assert_eq!(first(on(&db, id, "kept").await), -3);
        assert_eq!(first(on(&db, id, "not").await), 0);
        let last = on(&db, id, "not").await.pop().expect("one").start;
        assert_eq!((last - NOW) / 86_400, 3, "and the next few days");
    }

    /// A film on tonight is the catalogue's film; the news is not the film called The News.
    #[tokio::test]
    async fn the_guides_films_are_the_catalogues() {
        let db = Db::in_memory().await.expect("open");
        let mut ids = Vec::new();
        for (kind, title, year, votes) in [
            (MediaKind::Film, "Test Film", 1922, 90_000),
            (MediaKind::Film, "The News", 1999, 50_000),
            (MediaKind::Series, "A Test Show", 2004, 40_000),
        ] {
            let new = NewMediaItem {
                kind: Some(kind),
                primary_title: title.into(),
                release_year: Some(year),
                rating_votes: Some(votes),
                ..NewMediaItem::default()
            };
            let id = MediaRepository::new(&db)
                .insert(&new)
                .await
                .expect("a title");
            sqlx::query("UPDATE titles SET normalised = lower(title) WHERE media_item_id = ?")
                .bind(id)
                .execute(db.pool())
                .await
                .expect("as search looks for it");
            ids.push(id);
        }
        let s = service(vec![(
            "/l.m3u",
            Says::Text("#EXTM3U\n#EXTINF:-1 tvg-id=\"a\",One\nhttp://tv.example/1.ts\n"),
        )]);
        let (client, dir) = (fetch::client(), tempfile::tempdir().expect("a folder"));
        let place = Where::typed(&format!("{}/l.m3u", s.at)).expect("an address");
        let list = read(&client, &place).await.expect("read");
        let file = dir.path().join("guide.xml");
        let all = [
            programme("a", 0, 1, "<title>The News</title><category>News</category>"),
            programme("a", 1, 3, "<title>Film: Test Film (1922)</title><category>Film</category>"),
            programme("a", 3, 4, "<title>A Test Show</title><category>Drama series</category><episode-num system=\"xmltv_ns\">1.4.</episode-num>"),
        ];
        std::fs::write(&file, format!("<tv>{}</tv>", all.concat())).expect("written");
        let id = add(
            &db,
            &place,
            "Mine",
            Some(&file.to_string_lossy()),
            list,
            NOW,
        )
        .await
        .expect("added");
        guide(&db, &client, &only(&db).await, dir.path(), NOW)
            .await
            .expect("the guide");
        assert_eq!(super::place(&db, NOW).await.expect("placed"), 2);
        let is: Vec<_> = on(&db, id, "a")
            .await
            .into_iter()
            .map(|p| p.media_item_id)
            .collect();
        assert_eq!(is, [None, Some(ids[0]), Some(ids[2])]);
    }
}
