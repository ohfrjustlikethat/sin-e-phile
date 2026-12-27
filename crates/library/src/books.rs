//! Books and comics on this PC (Phase 26): which files are ones, what each says it is, and whose shelf it goes on.
//!
//! A film's file is matched against a catalogue that has nearly every film, and one it does not know is asked about.
//! Most books are in no catalogue here, so nothing is ever asked: a file is the work it says it is if the catalogue has
//! that one, and otherwise a work of its own, by its own names. When the catalogue learns of it later, the two become
//! one ([`adopt`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{
    FileMatch, LibraryRepository, LocalFile, Maker, MatchMethod, NewWork, Numbers,
    ProfileRepository, WorkNames, WorkRepository, FETCHED,
};
use sinephile_persistence::{Db, DbError};
use sinephile_reading::info::{Age, Direction, Info, Role};
use sinephile_reading::names::{named, Named};
use sinephile_reading::Book;
use sinephile_works::genres::genres;
use sinephile_works::index::{plain, Guess, WorkIndex};

use crate::scan::{folders_between, measured, record};

/// Files that are nothing but books, wherever they are.
const BOOKS: &[&str] = &["cbz", "cbr", "cb7", "epub", "mobi", "azw3", "azw"];
/// Files that are books in a folder of books, and anything at all elsewhere.
const BOOKS_HERE: &[&str] = &["pdf", "zip", "rar", "7z", "prc"];
/// Of all of those, the ones of words.
const PROSE: &[&str] = &["epub", "mobi", "azw3", "azw", "prc"];

/// A folder of pictures with no fewer pages than this is a book.
pub const FEWEST_PAGES: usize = 3;

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Whether a file is something to read. `reading` is for a folder somebody said is one of books.
pub fn is_book(path: &Path, reading: bool) -> bool {
    let e = extension(path);
    BOOKS.contains(&e.as_str()) || (reading && BOOKS_HERE.contains(&e.as_str()))
}

/// What a file is, as far as it says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct About {
    pub named: Named,
    pub info: Info,
    /// Words rather than pictures.
    pub prose: bool,
    /// Pictures that are one long strip, as only a webtoon's are.
    pub strip: bool,
}

/// What a file says it is: by its name and folders, and by what is inside. One that cannot be opened, locked or
/// broken, still has its name; why it cannot is said when somebody opens it.
pub fn about(root: &Path, path: &Path, scratch: &Path) -> About {
    let opened = sinephile_reading::open(path, scratch).ok();
    let prose = match &opened {
        Some(Book::Words(_)) => true,
        Some(Book::Pictures(_)) => false,
        None => PROSE.contains(&extension(path).as_str()),
    };
    let strip = matches!(&opened, Some(Book::Pictures(p)) if p.is_strip());
    let info = match opened {
        Some(Book::Words(w)) => w.info,
        Some(Book::Pictures(p)) => p.info,
        None => Info::default(),
    };
    // A folder of pictures has no extension: a dot in its name is only a dot.
    let stem = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    };
    let stem = stem
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    About {
        named: named(&folders_between(root, path), &stem, prose),
        info,
        prose,
        strip,
    }
}

/// A file placed: which work, and which part of it.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    guess: Guess,
    /// The work's name when the catalogue has none.
    title: String,
    numbers: Numbers,
    part: String,
}

fn said(text: Option<&String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// "3", "10.5".
fn number(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{n:.0}")
    } else {
        format!("{n}")
    }
}

/// The year a file gives. What a file of words says is when that file was made: 1999, of Sherlock Holmes.
fn year(about: &About) -> Option<i32> {
    let of_file = about.info.year.filter(|_| !about.prose);
    of_file.or(about.named.year)
}

fn place(about: &About) -> Placed {
    let About {
        named, info, prose, ..
    } = about;
    let title = said(info.title.as_ref());
    let series = said(info.series.as_ref());
    let makers: Vec<String> = info.people.iter().map(|(_, name)| name.clone()).collect();
    let mut guess = Guess {
        makers,
        year: year(about).map(i64::from),
        prose: *prose,
        ..Guess::default()
    };
    if *prose {
        // A novel is itself first, and one of a series second: the film was made of the novel. What its file is
        // called is only a guess at either: "Novelist, Ada - The Lamp".
        let own = title.clone().unwrap_or_else(|| named.series.clone());
        guess.names = vec![own.clone()];
        return match (series, info.volume.or(info.number)) {
            (Some(series), Some(n)) => {
                let numbers = Numbers {
                    volume: Some(n),
                    chapter: None,
                };
                guess.names.push(series.clone());
                Placed {
                    guess,
                    title: series,
                    numbers,
                    part: own,
                }
            }
            _ => Placed {
                guess,
                title: own.clone(),
                numbers: Numbers::default(),
                part: own,
            },
        };
    }

    guess.form = if info.manga || info.direction == Some(Direction::RightToLeft) {
        Some(Form::Manga)
    } else if info.language.as_deref() == Some("ko") || about.strip {
        Some(Form::Webtoon)
    } else {
        None
    };
    let work = series.unwrap_or_else(|| {
        if named.series.is_empty() {
            title.clone().unwrap_or_default()
        } else {
            named.series.clone()
        }
    });
    guess.names = vec![work.clone()];
    if !named.series.is_empty() && plain(&named.series) != plain(&work) {
        guess.names.push(named.series.clone());
    }
    let first = |span: Option<(f64, f64)>| span.map(|(first, _)| first);
    // The name was written for this file; what is inside was often written for the whole series.
    let mut numbers = Numbers {
        volume: first(named.volume),
        chapter: first(named.chapter),
    };
    if numbers == Numbers::default() && !named.special {
        numbers = Numbers {
            volume: info.volume,
            chapter: info.number,
        };
        // Some give a volume its number twice.
        if numbers.volume.is_some() && numbers.volume == numbers.chapter {
            numbers.chapter = None;
        }
    }
    let part = part_name(&work, named, numbers, title.as_ref());
    if named.special {
        // Beside the numbering, by its own name, or it would take the place of an issue of its number.
        numbers = Numbers::default();
    }
    Placed {
        guess,
        title: work,
        numbers,
        part,
    }
}

/// "Volume 3", "Volumes 1–3", "Chapter 12.5: The Ferry".
fn part_name(work: &str, named: &Named, numbers: Numbers, title: Option<&String>) -> String {
    let span = |one: &str, span: Option<(f64, f64)>, n: f64| match span {
        Some((a, b)) if b > a => format!("{one}s {}–{}", number(a), number(b)),
        _ => format!("{one} {}", number(n)),
    };
    let whole = match (numbers.volume, numbers.chapter) {
        (Some(v), None) => span("Volume", named.volume, v),
        (_, Some(c)) => span("Chapter", named.chapter, c),
        (None, None) => String::new(),
    };
    let own = named
        .title
        .as_ref()
        .or(title)
        .filter(|t| plain(t) != plain(work) && plain(t) != plain(&whole));
    match (whole.is_empty(), own) {
        _ if named.special => {
            let which = if whole.is_empty() {
                String::new()
            } else {
                format!(
                    " {}",
                    number(numbers.chapter.or(numbers.volume).unwrap_or(0.0))
                )
            };
            own.map_or_else(|| format!("Special{which}"), |t| format!("{t}{which}"))
        }
        (true, Some(own)) => own.clone(),
        (true, None) => work.to_owned(),
        (false, Some(own)) => format!("{whole}: {own}"),
        (false, None) => whole,
    }
}

/// What a comic's reader calls a chapter: "Issue 12: The Ferry".
pub fn as_issue(part: String) -> String {
    match part.strip_prefix("Chapter") {
        Some(rest) => format!("Issue{rest}"),
        None => part,
    }
}

/// The work a file tells of, for one the catalogue does not have.
fn own_work(about: &About, placed: &Placed) -> NewWork {
    let info = &about.info;
    let form = match placed.guess.form {
        Some(form) => form,
        None if about.prose => Form::Book,
        None if info.language.as_deref() == Some("ja") => Form::Manga,
        None => Form::Comic,
    };
    let mut kinds = genres(&info.genres);
    if info.age == Some(Age::Children) && !kinds.iter().any(|g| g == "Family") {
        kinds.push("Family".into());
    }
    let alone = placed.numbers == Numbers::default();
    NewWork {
        form,
        title: placed.title.clone(),
        names: Vec::new(),
        makers: info
            .people
            .iter()
            .map(|(role, name)| Maker {
                person_id: None,
                name: name.clone(),
                drew: *role == Role::Artist,
            })
            .collect(),
        genres: kinds,
        audience: None,
        year: year(about),
        ended: None,
        volumes: None,
        language: info.language.clone(),
        known: None,
        anilist: None,
        article: None,
        // What is said of the third volume is not what the series is about.
        synopsis: said(info.summary.as_ref()).filter(|_| alone),
        adult: false,
    }
}

/// Files books under their works, and remembers the works it makes.
pub struct Shelver {
    index: WorkIndex,
    /// Where one that has to be unpacked is, while it is looked at.
    scratch: PathBuf,
    /// Works made since the index was: by name, and whether they are of words.
    made: tokio::sync::Mutex<HashMap<(String, bool), i64>>,
}

impl Shelver {
    /// With the works there are now.
    pub async fn now(db: &Db) -> Result<Self, DbError> {
        Ok(Self {
            index: index(db).await?,
            scratch: std::env::temp_dir()
                .join(format!("sinephile-shelving-{}", std::process::id())),
            made: tokio::sync::Mutex::default(),
        })
    }

    /// Put a file on its shelf. Returns its work.
    pub async fn shelve(
        &self,
        db: &Db,
        root: &Path,
        file: &LocalFile,
    ) -> Result<Option<i64>, DbError> {
        let (path, root, scratch) = (
            PathBuf::from(&file.path),
            root.to_path_buf(),
            self.scratch.clone(),
        );
        // Opening one may unpack it.
        let Ok(about) = tokio::task::spawn_blocking(move || about(&root, &path, &scratch)).await
        else {
            return Ok(None);
        };
        let said = beside(db, Path::new(&file.path)).await?;
        self.put(db, file.id, &about, said).await.map(Some)
    }

    async fn put(
        &self,
        db: &Db,
        file: i64,
        about: &About,
        said: Option<i64>,
    ) -> Result<i64, DbError> {
        let works = WorkRepository::new(db);
        let mut placed = place(about);
        if placed.title.is_empty() {
            placed.title = "Unnamed".into();
            placed.part = placed.title.clone();
        }
        let work = match said.or_else(|| self.index.the_one(&placed.guess)) {
            Some(work) => work,
            None => {
                // Held while one is made: two volumes looked at together are of one work.
                let mut made = self.made.lock().await;
                let key = (plain(&placed.title), about.prose);
                match made.get(&key) {
                    Some(work) => *work,
                    None => {
                        let work = works.add(&[own_work(about, &placed)]).await?[0];
                        made.insert(key, work);
                        work
                    }
                }
            }
        };
        // A novel the catalogue has by itself is the whole of its work, whatever series its file puts it in.
        let itself = about.prose
            && self
                .index
                .get(work)
                .is_some_and(|w| plain(&w.title) != plain(&placed.title));
        let numbers = if itself {
            Numbers::default()
        } else {
            placed.numbers
        };
        let form = self.index.get(work).map(|w| w.form);
        // Unless the file itself says "Chapter".
        let comic = form.unwrap_or_else(|| own_work(about, &placed).form) == Form::Comic;
        if comic && !about.named.says_chapter {
            placed.part = as_issue(placed.part);
        }
        let part = works.part(work, numbers, &placed.part).await?;
        LibraryRepository::new(db)
            .set_match(
                file,
                &FileMatch {
                    media_item_id: part,
                    confidence: 1.0,
                    method: MatchMethod::Filename,
                    covers: 1,
                    confirmed: false,
                },
            )
            .await?;
        Ok(work)
    }
}

/// What a file's name says its series is.
fn series_of(path: &Path) -> String {
    let prose = PROSE.contains(&extension(path).as_str());
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    plain(&named(&[], &stem, prose).series)
}

/// The work somebody said the files beside this one are of, where they are named as one series: the next volume to
/// arrive goes where the others were put.
async fn beside(db: &Db, path: &Path) -> Result<Option<i64>, DbError> {
    let Some(folder) = path.parent() else {
        return Ok(None);
    };
    let placed = WorkRepository::new(db)
        .by_hand_in(&folder.to_string_lossy())
        .await?;
    let series = series_of(path);
    Ok(placed
        .iter()
        .find(|(other, _)| series_of(Path::new(other)) == series)
        .map(|(_, work)| *work))
}

/// "Wrong match?": somebody says whose these files are. Every part of `from` goes to `to`, or to a work of its own
/// where that is nothing the catalogue has, and stays there whatever is learnt later. Returns the work they are of now.
pub async fn choose(db: &Db, from: i64, to: Option<i64>) -> Result<i64, DbError> {
    let works = WorkRepository::new(db);
    let library = LibraryRepository::new(db);
    let files = works.files().await?;
    let to = match to {
        Some(to) => to,
        // Nothing but its files told of it: it is its own already.
        None if works.work(from).await?.is_none_or(|w| w.article.is_none()) => from,
        None => {
            let Some((_, _, first)) = files.iter().find(|(work, _, _)| *work == from) else {
                return Ok(from);
            };
            let path = PathBuf::from(&first.path);
            let folders = library.folders().await?;
            let root = folders
                .into_iter()
                .map(|f| PathBuf::from(f.path))
                .find(|root| path.starts_with(root))
                .or_else(|| path.parent().map(Path::to_path_buf))
                .unwrap_or_default();
            let scratch =
                std::env::temp_dir().join(format!("sinephile-choosing-{}", std::process::id()));
            let Ok(about) =
                tokio::task::spawn_blocking(move || about(&root, &path, &scratch)).await
            else {
                return Ok(from);
            };
            works.add(&[own_work(&about, &place(&about))]).await?[0]
        }
    };
    let theirs: Vec<i64> = files
        .into_iter()
        .filter(|(work, _, _)| *work == from)
        .map(|(_, _, file)| file.id)
        .collect();
    if to != from {
        works.become_work(from, to).await?;
    }
    for file in theirs {
        if let Some(matched) = library.match_of(file).await? {
            let by_hand = FileMatch {
                method: MatchMethod::Manual,
                confirmed: true,
                ..matched
            };
            library.set_match(file, &by_hand).await?;
        }
    }
    Ok(to)
}

/// Join works only files told of with the ones the catalogue has since learnt of. Those somebody has placed by hand
/// stay where they are. Returns how many found their own.
pub async fn adopt(db: &Db, index: &WorkIndex) -> Result<usize, DbError> {
    let repo = WorkRepository::new(db);
    let mut joined = 0;
    let theirs = repo.untold().await?;
    for work in repo.works(&theirs).await? {
        let guess = Guess {
            names: vec![work.title.clone()],
            makers: work.makers.iter().map(|m| m.name.clone()).collect(),
            year: work.year,
            prose: work.form.is_prose(),
            form: Some(work.form).filter(|f| *f == Form::Manga),
        };
        if let Some(known) = index.the_one(&guess) {
            if known != work.id && !theirs.contains(&known) {
                repo.become_work(work.id, known).await?;
                joined += 1;
            }
        }
    }
    Ok(joined)
}

/// Where the folders somebody said are of books are kept (settings): their ids, a space apart. In one of these a PDF, a
/// plain archive and a folder of pictures are books too.
const READING_FOLDERS: &str = "library.reading_folders";

pub async fn reading_folders(db: &Db) -> Result<Vec<i64>, DbError> {
    let kept = ProfileRepository::new(db).setting(READING_FOLDERS).await?;
    Ok(kept
        .unwrap_or_default()
        .split(' ')
        .filter_map(|id| id.parse().ok())
        .collect())
}

/// Say that a folder is one of books, or that it is not.
pub async fn set_reading_folder(db: &Db, folder: i64, reading: bool) -> Result<(), DbError> {
    let mut folders = reading_folders(db).await?;
    folders.retain(|id| *id != folder);
    if reading {
        folders.push(folder);
    }
    let kept: Vec<String> = folders.iter().map(i64::to_string).collect();
    ProfileRepository::new(db)
        .set_setting(READING_FOLDERS, &kept.join(" "))
        .await
}

/// Put a file the app fetched itself on its shelf: which part it is is known.
pub async fn keep(db: &Db, file: &Path, part: i64) -> Result<(), DbError> {
    let Some(found) = measured(file) else {
        return Ok(());
    };
    let (up, _) = record(db, FETCHED, &found).await?;
    let known = FileMatch {
        media_item_id: part,
        confidence: 1.0,
        method: MatchMethod::Metadata,
        covers: 1,
        confirmed: true,
    };
    LibraryRepository::new(db).set_match(up.id(), &known).await
}

/// Keep the files the app fetched itself within `cap` bytes: the least recently read go first, and never the one of
/// `part`, which somebody is about to read. Where they were in one that goes is kept. One that is gone already is
/// forgotten. Returns how many went.
pub async fn trim(db: &Db, cap: u64, part: Option<i64>) -> Result<usize, DbError> {
    let library = LibraryRepository::new(db);
    let files = WorkRepository::new(db).by_last_read(FETCHED).await?;
    let mut held: u64 = files.iter().map(|(_, f)| f.size.max(0) as u64).sum();
    let mut gone = 0;
    for (of, file) in files {
        if Path::new(&file.path).exists() {
            let wanted = part.is_some_and(|p| of == p);
            // One Windows will not delete goes another time.
            if held <= cap || wanted || std::fs::remove_file(&file.path).is_err() {
                continue;
            }
        }
        library.delete_file(file.id).await?;
        held -= file.size.max(0) as u64;
        gone += 1;
    }
    Ok(gone)
}

/// The index of every work, read now.
pub async fn index(db: &Db) -> Result<WorkIndex, DbError> {
    let names: Vec<WorkNames> = WorkRepository::new(db).names().await?;
    Ok(WorkIndex::new(names))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(folders: &[&str], stem: &str, info: Info, prose: bool) -> Placed {
        let folders: Vec<String> = folders.iter().map(|f| (*f).to_owned()).collect();
        place(&About {
            named: named(&folders, stem, prose),
            info,
            prose,
            strip: false,
        })
    }

    fn at(volume: Option<f64>, chapter: Option<f64>) -> Numbers {
        Numbers { volume, chapter }
    }

    #[test]
    fn an_ebooks_date_is_not_when_the_book_was_written() {
        let of = |stem: &str, prose| {
            let info = Info {
                title: Some("The Lamp".into()),
                year: Some(1999),
                ..Info::default()
            };
            told(&[], stem, info, prose).guess.year
        };
        assert_eq!(of("The Lamp", true), None);
        assert_eq!(of("The Lamp (1892)", true), Some(1892));
        assert_eq!(of("The Lamp", false), Some(1999));
    }

    #[test]
    fn a_volume_or_an_issue_is_a_part_of_its_series() {
        let p = told(
            &["Harbour Lights"],
            "Harbour Lights v03 (1988)",
            Info::default(),
            false,
        );
        assert_eq!(p.title, "Harbour Lights");
        assert_eq!(
            (p.numbers, p.part.as_str()),
            (at(Some(3.0), None), "Volume 3")
        );
        assert_eq!(p.guess.year, Some(1988));

        let p = told(
            &["Harbour Lights"],
            "Harbour Lights 012 - The Ferry",
            Info::default(),
            false,
        );
        assert_eq!(
            (p.numbers, p.part.as_str()),
            (at(None, Some(12.0)), "Chapter 12: The Ferry")
        );

        let p = told(&[], "Harbour Lights v01-03", Info::default(), false);
        assert_eq!(
            (p.numbers, p.part.as_str()),
            (at(Some(1.0), None), "Volumes 1–3")
        );

        let p = told(&[], "Harbour Lights Annual 2", Info::default(), false);
        assert_eq!(
            (p.numbers, p.title.as_str()),
            (Numbers::default(), "Harbour Lights")
        );
        assert_eq!(p.part, "Special 2");
    }

    #[test]
    fn what_is_inside_says_what_the_name_does_not() {
        let info = Info {
            series: Some("Harbour Lights".into()),
            title: Some("The Ferry".into()),
            volume: Some(2.0),
            number: Some(2.0),
            manga: true,
            ..Info::default()
        };
        let p = told(&[], "hl_scan_final", info.clone(), false);
        assert_eq!(p.guess.names, ["Harbour Lights", "hl scan final"]);
        assert_eq!(
            (p.numbers, p.part.as_str()),
            (at(Some(2.0), None), "Volume 2: The Ferry")
        );
        assert_eq!(p.guess.form, Some(Form::Manga));
        // A volume and a chapter in it are both said; and a series named as the file is, once.
        let issue = Info {
            number: Some(9.0),
            ..info.clone()
        };
        let p = told(&[], "Harbour Lights", issue, false);
        assert_eq!(p.numbers, at(Some(2.0), Some(9.0)));
        assert_eq!(p.guess.names, ["Harbour Lights"]);
        // The name's own number is this file's.
        let p = told(&[], "Harbour Lights v07", info, false);
        assert_eq!(p.numbers, at(Some(7.0), None));
    }

    #[test]
    fn a_novel_is_itself_and_one_of_its_series() {
        let info = |series: Option<&str>| Info {
            title: Some("The Lamp".into()),
            series: series.map(str::to_owned),
            volume: Some(4.0),
            people: vec![(Role::Writer, "Ada Novelist".into())],
            ..Info::default()
        };
        let p = told(&[], "Novelist, Ada - The Lamp", info(None), true);
        assert_eq!(
            (p.title.as_str(), p.part.as_str()),
            ("The Lamp", "The Lamp")
        );
        assert_eq!(p.numbers, Numbers::default());
        let p = told(&[], "x", info(Some("The Coast")), true);
        assert_eq!(
            (p.title.as_str(), p.part.as_str()),
            ("The Coast", "The Lamp")
        );
        assert_eq!(p.numbers, at(Some(4.0), None));
        assert_eq!(p.guess.names, ["The Lamp", "The Coast"]);
    }

    #[test]
    fn a_pdf_is_a_book_only_among_books() {
        assert!(is_book(Path::new("a/B.CBZ"), false) && is_book(Path::new("a.epub"), false));
        assert!(!is_book(Path::new("a.pdf"), false) && is_book(Path::new("a.pdf"), true));
        assert!(!is_book(Path::new("a.mkv"), true) && !is_book(Path::new("cbz"), true));
    }
}
