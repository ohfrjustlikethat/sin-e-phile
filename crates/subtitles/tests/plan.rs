//! What opens with a film: each branch of `plan`, against real files in a temporary
//! folder and a speech trace made from known lines.

use std::path::{Path, PathBuf};

use sinephile_persistence::repositories::SubtitleRepository;
use sinephile_persistence::Db;
use sinephile_subtitles::opensubtitles::OpenSubtitles;
use sinephile_subtitles::plan::{
    plan, same_track, Alignment, Asked, Before, Film, Plan, Show, Speech, Stream, Track, Wants,
};
use subtitle_align::cue::{cues, Format};

const DAY: &str = "2026-11-06";

/// Lines of dialogue: (start, end) ms over ten minutes, at irregular gaps as speech is.
/// (Lines every 4 s exactly would be periodic, and any 4 s shift would fit: the aligner
/// rightly refuses that.)
fn lines() -> Vec<(i64, i64)> {
    let mut seed = 7u64;
    let mut next = |n: i64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as i64 % n
    };
    let mut t = 5_000;
    let mut out = Vec::new();
    while t < 570_000 {
        let len = 700 + next(3_000);
        out.push((t, t + len));
        let long = next(8) == 0;
        t += len + 300 + next(if long { 9_000 } else { 2_000 });
    }
    out
}

struct Trace(Vec<bool>);
impl Speech for Trace {
    fn speech(&self) -> Option<Vec<bool>> {
        Some(self.0.clone())
    }
}

fn trace() -> Trace {
    let mut v = vec![false; 60_000];
    for (a, b) in lines() {
        v[(a / 10) as usize..(b / 10) as usize]
            .iter_mut()
            .for_each(|x| *x = true);
    }
    Trace(v)
}

fn srt(shift: i64, scale: f64) -> String {
    let f = |ms: i64| {
        let ms = (ms as f64 * scale) as i64 + shift;
        format!(
            "{:02}:{:02}:{:02},{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    };
    lines()
        .iter()
        .enumerate()
        .map(|(i, &(a, b))| format!("{}\n{} --> {}\nLine {i}\n\n", i + 1, f(a - 100), f(b + 400)))
        .collect()
}

/// A folder with a "film" (bytes enough to hash) and an English subtitle beside it.
fn folder(subtitle: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let film = dir.path().join("Sunrise.1927.mkv");
    std::fs::write(
        &film,
        (0..300_000u32).map(|i| (i % 253) as u8).collect::<Vec<_>>(),
    )
    .unwrap();
    std::fs::write(dir.path().join("Sunrise.1927.en.srt"), subtitle).unwrap();
    (dir, film)
}

fn wants() -> Wants {
    Wants {
        languages: vec!["en".into()],
        ..Wants::default()
    }
}

fn film<'a>(path: &'a Path, audio: Option<&'a str>, tracks: Vec<Track>) -> Film<'a> {
    Film {
        audio_language: audio,
        tracks,
        ..Film::on_disk(path, path.to_str().unwrap())
    }
}

fn track(id: i64, language: &str, title: &str, forced: bool) -> Track {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    Track {
        id,
        language: some(language),
        title: some(title),
        forced,
        sdh: false,
    }
}

async fn run(
    film: &Film<'_>,
    wants: &Wants,
    alignment: Alignment<'_>,
    data: &Path,
    db: &Db,
) -> sinephile_subtitles::plan::Plan {
    plan::<OpenSubtitles>(db, data, None, film, wants, alignment, DAY)
        .await
        .unwrap()
}

#[tokio::test]
async fn audio_in_your_language_needs_no_subtitles_unless_asked() {
    let (dir, path) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let f = film(&path, Some("eng"), vec![]);
    let p = run(&f, &wants(), Alignment::Duration(None), dir.path(), &db).await;
    assert!(matches!(p.show, Show::Off { .. }), "{:?}", p.show);
    let always = Wants {
        always: true,
        ..wants()
    };
    let p = run(&f, &always, Alignment::Duration(None), dir.path(), &db).await;
    assert!(matches!(p.show, Show::File { .. }), "{:?}", p.show);
}

#[tokio::test]
async fn an_embedded_track_in_your_language_is_shown_as_it_is() {
    let (dir, path) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let tracks = vec![track(2, "fra", "", false), track(3, "eng", "", false)];
    let f = film(&path, Some("ja"), tracks);
    let p = run(&f, &wants(), Alignment::Speech(&trace()), dir.path(), &db).await;
    assert_eq!(
        p.show,
        Show::Embedded { track_id: 3 },
        "embedded beats the file beside it"
    );
}

#[tokio::test]
async fn a_file_beside_the_film_is_aligned_to_its_speech() {
    let (dir, path) = folder(&srt(6_500, 1.0));
    let db = Db::in_memory().await.unwrap();
    let f = film(&path, Some("ja"), vec![]);
    let p = run(&f, &wants(), Alignment::Speech(&trace()), dir.path(), &db).await;
    let Show::File {
        path: out,
        note,
        language,
        in_step: true,
    } = &p.show
    else {
        panic!("{:?}", p.show)
    };
    assert!(note.starts_with("aligned"), "{note}");
    assert_eq!(language.as_deref(), Some("en"));
    assert!(out.starts_with(dir.path().join("cache").join("subtitles").join("aligned")));
    let fixed = cues(&std::fs::read_to_string(out).unwrap(), Format::Srt);
    let truth = cues(&srt(0, 1.0), Format::Srt);
    let landed = fixed
        .iter()
        .zip(&truth)
        .filter(|(a, b)| (a.start - b.start).abs() <= 150)
        .count();
    assert!(
        landed * 100 >= truth.len() * 95,
        "{landed}/{} ({note})",
        truth.len()
    );
    // The original is untouched.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Sunrise.1927.en.srt")).unwrap(),
        srt(6_500, 1.0)
    );
}

#[tokio::test]
async fn a_subtitle_for_other_speech_is_left_alone() {
    let (dir, path) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let f = film(&path, None, vec![]);
    // Speech nowhere near the subtitles' rhythm.
    let mut v = vec![false; 60_000];
    v.iter_mut()
        .enumerate()
        .for_each(|(i, x)| *x = (i / 700) % 5 == 0);
    let p = run(&f, &wants(), Alignment::Speech(&Trace(v)), dir.path(), &db).await;
    let Show::File {
        path: out, note, ..
    } = &p.show
    else {
        panic!()
    };
    assert!(note.starts_with("not aligned"), "{note}");
    assert_eq!(out, &dir.path().join("Sunrise.1927.en.srt"));
}

#[tokio::test]
async fn without_speech_the_films_length_fixes_a_framerate() {
    // Tier 0: subtitles timed 4.3% long run past the end of a 10-minute film.
    let (dir, path) = folder(&srt(0, 25.0 / 23.976));
    let db = Db::in_memory().await.unwrap();
    let f = film(&path, None, vec![]);
    let p = run(
        &f,
        &wants(),
        Alignment::Duration(Some(575_000)),
        dir.path(),
        &db,
    )
    .await;
    let Show::File { note, .. } = &p.show else {
        panic!("{:?}", p.show)
    };
    assert!(note.starts_with("scaled by 0.9"), "{note}");
}

#[tokio::test]
async fn the_nudge_from_last_time_comes_back() {
    let (dir, path) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let f = film(&path, None, vec![]);
    let first = run(&f, &wants(), Alignment::Duration(None), dir.path(), &db).await;
    assert_eq!(first.nudge_ms, 0);
    SubtitleRepository::new(&db)
        .set_nudge(
            &first.file_key,
            first.subtitle_key.as_deref().unwrap(),
            -400,
        )
        .await
        .unwrap();
    let again = run(&f, &wants(), Alignment::Duration(None), dir.path(), &db).await;
    assert_eq!(again.nudge_ms, -400);
    assert_eq!(
        first.file_key.len(),
        16,
        "keyed by the file's hash, so a move keeps it"
    );
}

#[test]
fn ffmpeg_hears_a_real_file() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("tone.mkv");
    let ok = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=500:duration=4",
            "-c:a",
            "aac",
        ])
        .arg(&clip)
        .status()
        .expect("FFmpeg must be on PATH")
        .success();
    assert!(ok);
    let trace =
        sinephile_subtitles::plan::ffmpeg_speech(clip.to_str().unwrap(), 600).expect("a trace");
    assert!(
        (395..=405).contains(&trace.len()),
        "4 s is 400 frames: {}",
        trace.len()
    );
    assert!(sinephile_subtitles::plan::ffmpeg_speech("nonexistent.mkv", 10).is_none());
}

/// A film alone in its folder, and subtitles made on this PC for it.
fn alone_with_made() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (dir, path) = folder(&srt(0, 1.0));
    for f in std::fs::read_dir(dir.path()).unwrap() {
        let f = f.unwrap().path();
        if f.extension().is_some_and(|e| e == "srt") {
            std::fs::remove_file(f).unwrap();
        }
    }
    let key = sinephile_subtitles::hash::of_file(&path)
        .ok()
        .flatten()
        .unwrap_or_else(|| path.to_str().unwrap().to_string());
    sinephile_subtitles::made::write_draft(dir.path(), &key, "en", &srt(0, 1.0)).unwrap();
    let made = sinephile_subtitles::made::finish(dir.path(), &key, "en").unwrap();
    (dir, path, made)
}

#[tokio::test]
async fn ones_made_here_are_shown_as_they_are_when_nothing_else_is_found() {
    let (dir, path, made) = alone_with_made();
    let db = Db::in_memory().await.unwrap();
    let f = film(&path, Some("ja"), vec![]);
    let p = run(&f, &wants(), Alignment::Speech(&trace()), dir.path(), &db).await;
    let Show::File {
        path: shown, note, ..
    } = &p.show
    else {
        panic!("{:?}", p.show)
    };
    assert_eq!(
        shown, &made,
        "not aligned: they were timed from this film's sound"
    );
    assert!(note.contains("made on this PC"), "{note}");
    assert_eq!(p.subtitle_key.as_deref(), Some("made"));
}

#[tokio::test]
async fn a_persons_subtitles_come_before_ones_made_here_and_a_forced_track_does_not() {
    let (dir, path, made) = alone_with_made();
    let db = Db::in_memory().await.unwrap();
    let track = |forced| Track {
        id: 4,
        language: Some("eng".into()),
        title: None,
        forced,
        sdh: false,
    };
    let f = film(&path, Some("ja"), vec![track(false)]);
    let p = run(&f, &wants(), Alignment::Duration(None), dir.path(), &db).await;
    assert_eq!(p.show, Show::Embedded { track_id: 4 });
    let f = film(&path, Some("ja"), vec![track(true)]);
    let p = run(&f, &wants(), Alignment::Duration(None), dir.path(), &db).await;
    assert!(
        matches!(&p.show, Show::File { path, .. } if *path == made),
        "{:?}",
        p.show
    );
}

#[test]
fn a_show_goes_on_with_the_track_it_was_watched_with() {
    let tracks = [
        track(1, "eng", "Signs", true),
        track(2, "eng", "", false),
        track(3, "eng", "SDH", false),
        track(4, "fra", "SDH", false),
    ];
    let pick = |l: Option<&str>, t: Option<&str>| same_track(&tracks, l, t).map(|t| t.id);
    assert_eq!(
        pick(Some("en"), Some("SDH")),
        Some(3),
        "the same name in the same language"
    );
    assert_eq!(
        pick(Some("fr"), Some("Full")),
        Some(4),
        "the language, if the name is gone"
    );
    assert_eq!(
        pick(Some("en"), None),
        Some(2),
        "a full track before a forced one"
    );
    assert_eq!(
        pick(Some("de"), Some("SDH")),
        None,
        "another language is another track"
    );
    assert_eq!(
        pick(None, Some("SDH")),
        None,
        "one with a language is not one without"
    );
    let unnamed = [
        track(1, "", "Stereo", false),
        track(2, "", "Commentary", false),
    ];
    assert_eq!(
        same_track(&unnamed, None, Some("Commentary")).map(|t| t.id),
        Some(2)
    );
    assert_eq!(
        same_track(&unnamed, None, None).map(|t| t.id),
        None,
        "nothing to go by"
    );
}

#[tokio::test]
async fn a_shows_subtitles_are_the_last_episodes() {
    let (dir, path) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let tracks = || {
        vec![
            track(1, "eng", "", false),
            track(2, "fra", "", false),
            track(3, "fra", "SDH", false),
        ]
    };
    let watched = |before: Before| Wants { before, ..wants() };
    let at = |w: Wants, audio: &'static str| {
        let (f, db, dir) = (film(&path, Some(audio), tracks()), &db, dir.path());
        async move { run(&f, &w, Alignment::Duration(None), dir, db).await }
    };
    // French ones chosen over English sound: again, with the shift they were given.
    let french = Before {
        language: Some("fr".into()),
        title: Some("SDH".into()),
        delay_ms: 400,
        ..Before::default()
    };
    let p = at(watched(french.clone()), "eng").await;
    assert_eq!(p.show, Show::Embedded { track_id: 3 });
    assert_eq!((p.nudge_ms, p.title.as_deref()), (400, Some("SDH")));
    // This episode's own shift is its own.
    SubtitleRepository::new(&db)
        .set_nudge(&p.file_key, "embedded:3", -100)
        .await
        .unwrap();
    assert_eq!(at(watched(french), "eng").await.nudge_ms, -100);
    // Turned off for the show: off, whatever the sound.
    let off = Before {
        off: true,
        ..Before::default()
    };
    assert!(matches!(
        at(watched(off), "jpn").await.show,
        Show::Off { .. }
    ));
    // A language this episode does not have: as if nothing had been chosen.
    let korean = Before {
        language: Some("ko".into()),
        delay_ms: 400,
        ..Before::default()
    };
    assert!(matches!(
        at(watched(korean.clone()), "eng").await.show,
        Show::Off { .. }
    ));
    let p = at(watched(korean), "jpn").await;
    assert_eq!(
        (p.show, p.nudge_ms),
        (Show::Embedded { track_id: 1 }, 0),
        "and no shift meant for others"
    );
}

#[tokio::test]
async fn a_shift_given_to_other_subtitles_is_not_added_to_ones_put_in_step() {
    let (dir, path) = folder(&srt(1_500, 1.0));
    let db = Db::in_memory().await.unwrap();
    let w = Wants {
        before: Before {
            language: Some("en".into()),
            delay_ms: 900,
            ..Before::default()
        },
        ..wants()
    };
    let f = film(&path, Some("ja"), vec![]);
    let p = run(&f, &w, Alignment::Speech(&trace()), dir.path(), &db).await;
    assert!(
        matches!(p.show, Show::File { in_step: true, .. }),
        "{:?}",
        p.show
    );
    assert_eq!(p.nudge_ms, 0);
    // Where nothing puts them in step, the shift is what does.
    let p = run(&f, &w, Alignment::Duration(None), dir.path(), &db).await;
    assert!(
        matches!(p.show, Show::File { in_step: false, .. }),
        "{:?}",
        p.show
    );
    assert_eq!(p.nudge_ms, 900);
}

#[tokio::test]
async fn one_passed_over_is_not_shown_again_and_the_next_is() {
    let (dir, path) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let repo = SubtitleRepository::new(&db);
    let f = film(
        &path,
        Some("ja"),
        vec![track(1, "eng", "", false), track(2, "eng", "SDH", false)],
    );
    let english = Wants {
        languages: vec!["en".into()],
        ..Wants::default()
    };
    let next = || run(&f, &english, Alignment::Duration(None), dir.path(), &db);
    let mut seen = vec![];
    for _ in 0..3 {
        let p = next().await;
        let key = p.subtitle_key.clone().expect("another");
        repo.reject(&p.file_key, &key).await.unwrap();
        seen.push(key);
    }
    assert_eq!(
        seen,
        ["embedded:1", "embedded:2", "file:Sunrise.1927.en.srt"]
    );
    let p = next().await;
    assert!(
        matches!(p.show, Show::Off { .. }),
        "none left: {:?}",
        p.show
    );
    repo.accept(&p.file_key, Some("embedded:2")).await.unwrap();
    assert_eq!(
        next().await.show,
        Show::Embedded { track_id: 2 },
        "chosen by hand after all"
    );
    repo.accept(&p.file_key, None).await.unwrap();
    assert_eq!(
        next().await.show,
        Show::Embedded { track_id: 1 },
        "the round starts again"
    );
}

#[tokio::test]
async fn a_second_language_goes_with_the_first() {
    let (dir, path) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let two = |second: &str| Wants {
        second: Some(second.into()),
        ..wants()
    };
    let tracks = vec![track(1, "fra", "", false), track(2, "jpn", "", false)];
    let second = |p: &Plan| p.second.as_ref().map(|(_, show)| show.clone());
    let f = film(&path, Some("jpn"), tracks.clone());
    let p = run(&f, &two("ja"), Alignment::Duration(None), dir.path(), &db).await;
    assert!(matches!(p.show, Show::File { .. }), "{:?}", p.show);
    assert_eq!(second(&p), Some(Show::Embedded { track_id: 2 }));
    // The one language twice is one.
    let once = run(&f, &two("en"), Alignment::Duration(None), dir.path(), &db).await;
    assert_eq!(second(&once), None);
    // Nothing shown, nothing beside it.
    let own = film(&path, Some("eng"), tracks);
    let p = run(&own, &two("ja"), Alignment::Duration(None), dir.path(), &db).await;
    assert!(matches!(p.show, Show::Off { .. }));
    assert_eq!(second(&p), None);
}

#[tokio::test]
async fn the_other_files_beside_the_film_are_offered_whatever_is_shown() {
    let (dir, path) = folder(&srt(0, 1.0));
    for name in ["Sunrise.1927.en.sdh.srt", "Sunrise.1927.de.srt"] {
        std::fs::write(dir.path().join(name), srt(0, 1.0)).unwrap();
    }
    let db = Db::in_memory().await.unwrap();
    let names = |p: &Plan| {
        let mut all: Vec<_> = p.others.iter().map(|f| f.origin.key()).collect();
        all.sort();
        all
    };
    let f = film(&path, Some("ja"), vec![]);
    let p = run(&f, &wants(), Alignment::Duration(None), dir.path(), &db).await;
    let (plain, described, german) = (
        "file:Sunrise.1927.en.srt",
        "file:Sunrise.1927.en.sdh.srt",
        "file:Sunrise.1927.de.srt",
    );
    assert_eq!(p.subtitle_key.as_deref(), Some(plain));
    assert_eq!(names(&p), [german, described]);
    // For a viewer who wants the sounds described: the other way round.
    let deaf = Wants {
        sdh: true,
        ..wants()
    };
    let p = run(&f, &deaf, Alignment::Duration(None), dir.path(), &db).await;
    assert_eq!(p.subtitle_key.as_deref(), Some(described));
    assert_eq!(names(&p), [german, plain]);
    // Off, because the film speaks the viewer's language: all three are there to choose.
    let own = film(&path, Some("eng"), vec![]);
    let p = run(&own, &wants(), Alignment::Duration(None), dir.path(), &db).await;
    assert!(matches!(p.show, Show::Off { .. }));
    assert_eq!(names(&p).len(), 3);
}

/// A torrent's stream: what it was asked for is counted.
struct Swarm {
    subtitle: PathBuf,
    hashed: std::sync::atomic::AtomicU32,
    fetched: std::sync::Mutex<Vec<u32>>,
}
impl Stream for Swarm {
    fn hash(&self) -> Asked<'_, String> {
        self.hashed
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async { Some("8e245d9679d31e12".to_string()) })
    }
    fn fetch(&self, index: u32) -> Asked<'_, PathBuf> {
        self.fetched.lock().unwrap().push(index);
        Box::pin(async { Some(self.subtitle.clone()) })
    }
}

#[tokio::test]
async fn subtitles_in_the_torrent_are_fetched_when_they_are_the_ones() {
    let (dir, _) = folder(&srt(0, 1.0));
    let db = Db::in_memory().await.unwrap();
    let swarm = Swarm {
        subtitle: dir.path().join("Sunrise.1927.en.srt"),
        hashed: 0.into(),
        fetched: std::sync::Mutex::default(),
    };
    let files = ["Sunrise.mkv", "Subs/French.srt", "Subs/English.srt"];
    let torrent: Vec<(u32, String)> = (0..).zip(files.map(String::from)).collect();
    let f = |tracks| Film {
        target: "http://127.0.0.1:9/a/b",
        local: None,
        key: Some("torrent:b".into()),
        audio_language: Some("de"),
        tracks,
        torrent: torrent.clone(),
        file_index: 0,
        stream: Some(&swarm),
    };
    let p = run(
        &f(vec![]),
        &wants(),
        Alignment::Duration(None),
        dir.path(),
        &db,
    )
    .await;
    assert!(
        matches!(&p.show, Show::File { path, .. } if *path == swarm.subtitle),
        "{:?}",
        p.show
    );
    assert_eq!(p.subtitle_key.as_deref(), Some("torrent:Subs/English.srt"));
    assert_eq!(
        p.file_key, "torrent:b",
        "kept by the torrent, not by an address that changes"
    );
    assert_eq!(*swarm.fetched.lock().unwrap(), [2]);
    // An English track inside the film: nothing is asked of the swarm.
    let p = run(
        &f(vec![track(1, "eng", "", false)]),
        &wants(),
        Alignment::Duration(None),
        dir.path(),
        &db,
    )
    .await;
    assert_eq!(p.show, Show::Embedded { track_id: 1 });
    assert_eq!(swarm.fetched.lock().unwrap().len(), 1);
    assert_eq!(
        swarm.hashed.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "with no provider, no hash either"
    );
}
