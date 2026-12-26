//! The player against a real clip, headless (no window, no sound card needed).
//!
//! Needs `lib/libmpv-2.dll` (`python tools/mpv/fetch.py`) and FFmpeg on PATH, as CI
//! provides. Missing either is a failure with instructions, never a silent skip.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sinephile_player::{dll_path, Options, Player};

/// 6 s, 640×360 at 25 fps, two audio tracks (eng, fra) and one subtitle track (eng).
fn clip(dir: &Path) -> PathBuf {
    let srt = dir.join("subs.srt");
    std::fs::write(&srt, "1\n00:00:00,500 --> 00:00:05,000\nA test subtitle.\n").unwrap();
    let out = dir.join("clip.mkv");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=25:duration=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=660:duration=6",
            "-i",
        ])
        .arg(&srt)
        .args([
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-map",
            "2:a",
            "-map",
            "3:s",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-g",
            "25",
            "-c:a",
            "aac",
            "-c:s",
            "srt",
            "-metadata:s:a:0",
            "language=eng",
            "-metadata:s:a:1",
            "language=fra",
            "-metadata:s:s:0",
            "language=eng",
        ])
        .arg(&out)
        .status()
        .expect("FFmpeg must be on PATH to build the test clip");
    assert!(status.success(), "ffmpeg failed");
    out
}

fn player() -> Player {
    let dll = dll_path();
    assert!(
        dll.is_file(),
        "{} is missing: run `python tools/mpv/fetch.py`",
        dll.display()
    );
    Player::new(
        &dll,
        &Options {
            headless: true,
            ..Default::default()
        },
    )
    .expect("player")
}

fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_clip_loads_plays_and_reports_its_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_loaded(Duration::from_secs(10)).unwrap();
    let first = p.wait_first_frame(Duration::from_secs(10)).unwrap();
    println!("first frame (headless, local): {first:?}");

    let s = p.state();
    assert!((s.duration.unwrap() - 6.0).abs() < 0.1, "{s:?}");
    wait_until("time to advance", || {
        p.state().position.unwrap_or(0.0) > 0.3
    });

    let tracks = p.tracks();
    let audio: Vec<_> = tracks.iter().filter(|t| t.kind == "audio").collect();
    let subs: Vec<_> = tracks.iter().filter(|t| t.kind == "sub").collect();
    assert_eq!(audio.len(), 2, "{tracks:?}");
    assert_eq!(audio[1].lang.as_deref(), Some("fra"));
    assert_eq!(subs.len(), 1);

    p.set_audio(audio[1].id).unwrap();
    wait_until("the French track to be selected", || {
        p.tracks()
            .iter()
            .any(|t| t.kind == "audio" && t.lang.as_deref() == Some("fra") && t.selected)
    });
    p.set_subtitles(None).unwrap();
    wait_until("subtitles off", || {
        !p.tracks().iter().any(|t| t.kind == "sub" && t.selected)
    });
}

#[test]
fn a_subtitle_beside_the_file_is_not_loaded_behind_the_chains_back() {
    // mpv's own sub-auto would load it unaligned; the chain must be the only one.
    let dir = tempfile::tempdir().unwrap();
    let film = clip(dir.path());
    std::fs::write(
        film.with_extension("en.srt"),
        "1
00:00:01,000 --> 00:00:02,000
Beside.
",
    )
    .unwrap();
    let p = player();
    p.load(film.to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let subs = p.tracks().into_iter().filter(|t| t.kind == "sub").count();
    assert_eq!(subs, 1, "only the embedded track");
}

#[test]
fn an_outside_subtitle_loads_shifts_and_keeps_its_style() {
    // SPEC.md Phase 10: a file found beside the film or downloaded, loaded and selected;
    // the nudge moves it; the style is accepted.
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let outside = dir.path().join("outside.fr.srt");
    std::fs::write(
        &outside,
        "1
00:00:01,000 --> 00:00:04,000
Un sous-titre.
",
    )
    .unwrap();
    p.add_subtitle(outside.to_str().unwrap(), "Downloaded", Some("fr"))
        .unwrap();
    wait_until("the outside subtitle to be selected", || {
        p.tracks()
            .iter()
            .any(|t| t.kind == "sub" && t.selected && t.lang.as_deref() == Some("fr"))
    });
    assert_eq!(p.tracks().iter().filter(|t| t.kind == "sub").count(), 2);
    let subs: Vec<_> = p.tracks().into_iter().filter(|t| t.kind == "sub").collect();
    assert_eq!(
        subs.iter().map(|t| t.external).collect::<Vec<_>>(),
        [false, true],
        "the embedded one and the added file are told apart"
    );
    p.set_subtitle_delay(-0.3).unwrap();
    assert!((p.subtitle_delay() + 0.3).abs() < 1e-6);
    p.set_subtitle_style(&sinephile_player::SubtitleStyle {
        background: true,
        ..Default::default()
    })
    .unwrap();
}

#[test]
fn a_subtitle_still_being_made_is_read_again_as_one_track_under_its_own_name() {
    // D100: `sub-reload` would lose the title, and the next draft would then be added beside it.
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let draft = dir.path().join("made.srt");
    let path = draft.to_str().unwrap();
    let line = |text: &str| format!("1\n00:00:00,000 --> 00:01:00,000\n{text}\n");
    let made = || {
        let all: Vec<_> = p
            .tracks()
            .into_iter()
            .filter(|t| t.external && t.title.as_deref() == Some("Made here"))
            .collect();
        assert!(all.len() < 2, "one track, however often it is read again");
        all.into_iter().next()
    };
    std::fs::write(&draft, line("First.")).unwrap();
    p.add_subtitle(path, "Made here", Some("en")).unwrap();
    wait_until("the draft to show", || made().is_some_and(|t| t.selected));

    std::fs::write(&draft, line("First, and more.")).unwrap();
    p.renew_subtitle(&made().unwrap(), path, "Made here", Some("en"))
        .unwrap();
    wait_until("what was added to it to show", || {
        p.property("sub-text").as_deref() == Some("First, and more.")
    });
    assert!(made().is_some_and(|t| t.selected));

    // The viewer has turned them off: it is read again and stays off.
    p.set_subtitles(None).unwrap();
    wait_until("subtitles off", || made().is_some_and(|t| !t.selected));
    p.renew_subtitle(&made().unwrap(), path, "Made here", Some("en"))
        .unwrap();
    wait_until("the track to be back", || made().is_some());
    assert!(!made().unwrap().selected);
}

#[test]
fn chapters_are_listed_and_the_current_one_is_known() {
    let dir = tempfile::tempdir().unwrap();
    let meta = dir.path().join("chapters.txt");
    std::fs::write(
        &meta,
        ";FFMETADATA1
[CHAPTER]
TIMEBASE=1/1000
START=0
END=3000
title=Opening
[CHAPTER]
TIMEBASE=1/1000
START=3000
END=6000
title=The Storm
",
    )
    .unwrap();
    let out = dir.path().join("chaptered.mkv");
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(clip(dir.path()))
        .arg("-i")
        .arg(&meta)
        .args(["-map_metadata", "1", "-map_chapters", "1", "-c", "copy"])
        .arg(&out)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let p = player();
    p.load(out.to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let chapters = p.chapters();
    assert_eq!(chapters.len(), 2, "{chapters:?}");
    assert_eq!(chapters[1].title.as_deref(), Some("The Storm"));
    assert!((chapters[1].time - 3.0).abs() < 0.01);
    p.seek_to_and_wait(4.0, Duration::from_secs(10)).unwrap();
    assert_eq!(p.state().chapter, Some(1));
}

#[test]
fn thumbnail_sheets_are_made_from_a_file() {
    // Phase 11: one tile per 10 s; a 6 s clip is one sheet with one tile used.
    let dir = tempfile::tempdir().unwrap();
    let film = clip(dir.path());
    let out = dir.path().join("thumbs");
    let sheets = sinephile_player::thumbs::generate(&film, &out, 360.0 / 640.0).unwrap();
    assert_eq!(sheets.count, 1);
    assert_eq!((sheets.tile_width, sheets.tile_height), (160, 90));
    assert!(sinephile_player::thumbs::sheet_path(&out, 0).is_file());
    assert_eq!(sinephile_player::thumbs::finished(&out), Some(sheets));
}

#[test]
fn a_preview_frame_is_cut_once_kept_and_never_left_half_made() {
    // Phase 22, D96: hover previews for films on this PC.
    use sinephile_player::preview;
    let dir = tempfile::tempdir().unwrap();
    let film = clip(dir.path());
    let cache = dir.path().join("previews").join("film");
    let first = preview::frame(&film, &cache, 6.0, 0).expect("a frame");
    let bytes = std::fs::read(&first).unwrap();
    assert_eq!(&bytes[..2], &[0xFF, 0xD8], "a JPEG");
    let made = std::fs::metadata(&first).unwrap().len();
    let again = Instant::now();
    assert_eq!(preview::frame(&film, &cache, 6.0, 0).unwrap(), first);
    assert!(
        again.elapsed() < Duration::from_millis(50),
        "kept, not cut again"
    );
    assert_eq!(std::fs::metadata(&first).unwrap().len(), made);
    for i in 1..preview::FRAMES {
        assert!(preview::frame(&film, &cache, 6.0, i).unwrap().is_file());
    }
    // Not a film: an error, and nothing half made left behind.
    let junk = dir.path().join("notes.mkv");
    std::fs::write(&junk, b"not a film").unwrap();
    let elsewhere = dir.path().join("previews").join("junk");
    assert!(preview::frame(&junk, &elsewhere, 6.0, 0).is_err());
    let left: Vec<_> = std::fs::read_dir(&elsewhere)
        .map(|d| d.flatten().count())
        .into_iter()
        .collect();
    assert!(left.iter().all(|n| *n == 0), "{left:?}");
}

#[test]
fn hdr_is_passed_through_on_an_hdr_display_and_tone_mapped_on_sdr() {
    // Appendix F, I19: the choice, and this libmpv taking both (an unknown option fails Player::new).
    use sinephile_player::hdr_options;
    assert_eq!(
        hdr_options(true, true)[0],
        ("target-colorspace-hint", "yes")
    );
    assert_eq!(
        hdr_options(false, true)[0],
        ("target-colorspace-hint", "no")
    );
    assert_eq!(
        hdr_options(false, false)[2],
        ("hdr-compute-peak", "no"),
        "Tier 0: no shader every frame"
    );
    let dir = tempfile::tempdir().unwrap();
    // 2 s of 10-bit H.265, PQ transfer and BT.2020 primaries: HDR10 as a film carries it.
    let hdr = dir.path().join("hdr.mkv");
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=25:duration=2",
        ])
        .args([
            "-c:v",
            "libx265",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p10le",
        ])
        .args([
            "-x265-params",
            "log-level=error:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc",
        ])
        .args([
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "smpte2084",
            "-colorspace",
            "bt2020nc",
        ])
        .arg(&hdr)
        .status()
        .expect("FFmpeg must be on PATH");
    assert!(made.success(), "FFmpeg with libx265");
    for display in [true, false] {
        let p = Player::new(
            &dll_path(),
            &Options {
                headless: true,
                hdr_display: display,
                hdr_peak_detect: !display,
                ..Default::default()
            },
        )
        .expect("this libmpv takes the HDR options");
        p.load(hdr.to_str().unwrap(), None).unwrap();
        p.wait_loaded(Duration::from_secs(10)).unwrap();
        p.wait_first_frame(Duration::from_secs(10)).unwrap();
        wait_until("the picture's parameters", || {
            p.state().video_size.is_some()
        });
        assert!(p.video_hdr(), "a PQ film is HDR (HDR display {display})");
        p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
        p.wait_loaded(Duration::from_secs(10)).unwrap();
        p.wait_first_frame(Duration::from_secs(10)).unwrap();
        wait_until("the picture's parameters", || {
            p.state().video_size.is_some()
        });
        assert!(!p.video_hdr(), "an SDR film is not");
    }
}

#[test]
fn sound_off_before_a_film_loads_it_without_audio_and_on_brings_it_back() {
    // Appendix F, I20: what the app does when another app holds the sound device.
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.set_sound(false).unwrap();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_loaded(Duration::from_secs(10)).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let playing_audio = |p: &Player| p.tracks().iter().any(|t| t.kind == "audio" && t.selected);
    assert!(!playing_audio(&p), "{:?}", p.tracks());
    assert_eq!(
        p.tracks().iter().filter(|t| t.kind == "audio").count(),
        2,
        "the tracks are still there"
    );
    p.set_sound(true).unwrap();
    wait_until("the film's audio to be picked again", || playing_audio(&p));
}

#[test]
fn audio_delay_picture_and_stats_are_set_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    p.set_audio_delay(0.25).unwrap();
    assert!((p.audio_delay() - 0.25).abs() < 1e-6);
    p.set_picture(10, -5, 200).unwrap(); // saturation clamped to 100
    let stats = p.stats();
    let get = |k: &str| stats.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
    assert_eq!(get("Video").as_deref(), Some("h264"), "{stats:?}");
    assert_eq!(get("Size").as_deref(), Some("640×360"));
    assert_eq!(get("Audio delay").as_deref(), Some("+250 ms"));
}

#[test]
fn a_click_on_the_picture_is_reported_and_mpv_does_nothing_itself() {
    // Phase 16: the picture is mpv's window, so the page never saw a click to pause.
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let heard = Arc::new(Mutex::new(Vec::<String>::new()));
    let h = heard.clone();
    p.on_pointer(Box::new(move |what| {
        h.lock().unwrap().push(what.to_string())
    }));

    p.press_key("MBTN_LEFT").unwrap();
    wait_until("the click reported", || {
        heard.lock().unwrap().iter().any(|w| w == "click")
    });
    // A double click is the page's to recognise from two clicks: mpv does not report one.
    p.press_key("MBTN_LEFT_DBL").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!heard.lock().unwrap().iter().any(|w| w == "double"));
    // mpv's own bindings stay off: it paused for neither, nor for its usual pause key.
    p.press_key("SPACE").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!p.state().paused);
}

#[test]
fn the_shape_and_zoom_reach_the_playing_film() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let num = |k: &str| p.property(k).and_then(|v| v.parse::<f64>().ok());

    p.set_framing("4:3", 200).unwrap();
    assert_eq!(num("video-zoom"), Some(1.0));
    assert_eq!(num("panscan"), Some(0.0));
    // mpv reports the override as a number: 4:3 is 1.333.
    let ratio = num("video-aspect-override").unwrap();
    assert!((ratio - 4.0 / 3.0).abs() < 0.01, "{ratio}");

    p.set_framing("fill", 100).unwrap();
    assert_eq!(num("panscan"), Some(1.0));
    assert_eq!(num("video-zoom"), Some(0.0));
    assert_eq!(num("video-aspect-override"), Some(-1.0));
}

#[test]
fn an_exact_seek_lands_on_the_frame_asked_for() {
    // Phase 8 E3: "Seeking is frame-accurate and responsive."
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_loaded(Duration::from_secs(10)).unwrap();
    // Seeking before playback has started can be superseded by the initial start; a
    // player only offers seeking once the first frame is up, so the test does the same.
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    p.set_paused(true).unwrap();
    // 3.52 s is between keyframes (one per second), so a keyframe seek would miss it.
    for target in [3.52, 1.08, 5.2] {
        let start = Instant::now();
        p.seek_to_and_wait(target, Duration::from_secs(5)).unwrap();
        let took = start.elapsed();
        let at = p.state().position.unwrap();
        println!("seek to {target}: landed at {at:.3} in {took:?}");
        assert!(
            (at - target).abs() < 1.0 / 25.0,
            "landed at {at}, wanted {target}"
        );
        assert!(took < Duration::from_millis(500), "seek took {took:?}");
    }
    p.frame_step(true).unwrap();
    wait_until("one frame forward", || {
        p.state().position.is_some_and(|t| (t - 5.24).abs() < 0.02)
    });
}

#[test]
fn speed_volume_and_pause_take_effect() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_loaded(Duration::from_secs(10)).unwrap();
    p.set_speed(1.5).unwrap();
    p.set_volume(40.0).unwrap();
    p.set_muted(true).unwrap();
    p.set_paused(true).unwrap();
    wait_until("the settings", || {
        let s = p.state();
        s.paused && s.muted && (s.speed - 1.5).abs() < 1e-6 && (s.volume - 40.0).abs() < 1e-6
    });
}

#[test]
fn resuming_starts_where_it_left_off() {
    // Phase 8 E4's mechanism: a load with a start position.
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), Some(4.0))
        .unwrap();
    p.wait_loaded(Duration::from_secs(10)).unwrap();
    p.set_paused(true).unwrap();
    wait_until("the start position", || {
        p.state().position.is_some_and(|t| t >= 3.95)
    });
}

#[test]
fn a_file_that_cannot_be_opened_is_an_error_not_a_hang() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    let missing = dir.path().join("not-here.mkv");
    p.load(missing.to_str().unwrap(), None).unwrap();
    let err = p.wait_loaded(Duration::from_secs(10)).unwrap_err();
    assert!(err.to_string().starts_with("could not play this"), "{err}");
}

#[test]
fn a_still_frame_can_be_saved_for_the_pause_overlay() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    p.set_paused(true).unwrap();
    let jpeg = p
        .capture_still(&dir.path().join("still.jpg"), Duration::from_secs(5))
        .unwrap();
    assert!(sinephile_player::still::is_complete_jpeg(&jpeg));
    assert!(jpeg.len() > 1000);
}

#[test]
fn a_second_language_shows_beside_the_first() {
    // Appendix F, I06.
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    let file = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, format!("1\n00:00:00,000 --> 00:01:00,000\n{text}\n")).unwrap();
        path.to_str().unwrap().to_string()
    };
    p.add_subtitle(&file("a.srt", "Good evening."), "First", Some("en"))
        .unwrap();
    p.add_second_subtitle(&file("b.srt", "Bonsoir."), "Second", Some("fr"))
        .unwrap();
    wait_until("both to show", || {
        p.property("sub-text").as_deref() == Some("Good evening.")
            && p.property("secondary-sub-text").as_deref() == Some("Bonsoir.")
    });
    let which = |f: fn(&sinephile_player::Track) -> bool| {
        let t: Vec<_> = p
            .tracks()
            .into_iter()
            .filter(|t| t.kind == "sub" && f(t))
            .collect();
        assert_eq!(t.len(), 1, "{t:?}");
        t[0].title.clone().unwrap()
    };
    assert_eq!(
        (which(|t| t.selected), which(|t| t.second)),
        ("First".into(), "Second".into())
    );
    p.set_second_subtitles(None).unwrap();
    wait_until("one again", || p.tracks().iter().all(|t| !t.second));
    assert_eq!(which(|t| t.selected), "First");
}

#[test]
fn a_part_plays_over_and_over_until_it_is_let_go() {
    // Appendix F, I09.
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    // The end is marked as it plays, so by the time the player hears of it the picture is a little past it.
    p.seek_to_and_wait(1.8, Duration::from_secs(5)).unwrap();
    p.set_repeat(Some(1.0), Some(1.6)).unwrap();
    let mut back = 0;
    let mut last = 1.8;
    wait_until("the part to come round twice", || {
        let at = p.state().position.unwrap_or(last);
        assert!(at < 2.2, "it ran past the end of the part, to {at}");
        back += u32::from(at < last - 0.2);
        last = at;
        back >= 2
    });
    p.set_repeat(None, None).unwrap();
    wait_until("the film to go on", || {
        p.state().position.unwrap_or(0.0) > 2.2
    });
}

#[test]
fn interlaced_television_is_deinterlaced_and_a_film_is_left_alone() {
    // Appendix F, I10. Half the lines are a fiftieth of a second later than the rest: put right, each half becomes a
    // picture of its own, so 25 frames a second come out as 50.
    let dir = tempfile::tempdir().unwrap();
    let tv = dir.path().join("tv.ts");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=720x576:rate=50:duration=6,tinterlace=interleave_top,fieldorder=tff")
        .args(["-c:v", "mpeg2video", "-flags", "+ilme+ildct", "-b:v", "4M"])
        .arg(&tv)
        .status()
        .unwrap();
    assert!(made.success());
    let rates = |path: &Path| {
        let p = player();
        p.load(path.to_str().unwrap(), None).unwrap();
        p.wait_first_frame(Duration::from_secs(10)).unwrap();
        let num = |k: &str| p.property(k).and_then(|v| v.parse::<f64>().ok());
        wait_until("a steady rate", || {
            num("estimated-vf-fps").is_some_and(|f| f > 1.0)
                && p.state().position.unwrap_or(0.0) > 1.5
        });
        (
            num("container-fps").unwrap(),
            num("estimated-vf-fps").unwrap(),
        )
    };
    let (file, shown) = rates(&tv);
    assert!(
        (file - 25.0).abs() < 0.1 && (shown - 50.0).abs() < 1.0,
        "{file} -> {shown}"
    );
    let (file, shown) = rates(&clip(dir.path()));
    assert!(
        (file - shown).abs() < 1.0,
        "a film's frames are its own: {file} -> {shown}"
    );
}

/// The loudness range (EBU R128, in LU) and the loudness of what comes out of `filter` on a talk beside an explosion.
fn loudness(filter: &str) -> (f64, f64) {
    // Speech for eight seconds, then a scene 20 dB louder, four times over.
    let source = "anoisesrc=color=pink:sample_rate=48000:duration=64:seed=7,volume='if(lt(mod(t,16),8),0.06,0.6)':eval=frame";
    let out = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-nostats",
            "-f",
            "lavfi",
            "-i",
            source,
            "-af",
        ])
        .arg(format!("{filter}ebur128=framelog=quiet"))
        .args(["-f", "null", "-"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    let summary = &said[said.rfind("Summary:").expect(&said)..];
    let num = |k: &str| -> f64 {
        let at = summary.find(k).unwrap() + k.len();
        summary[at..]
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    (num("LRA:"), num("I:"))
}

#[test]
fn night_mode_brings_talk_and_explosions_together() {
    // Appendix F, I04: the filter does it, and mpv takes the filter and lets it go.
    let night = sinephile_player::NIGHT;
    let inner = night
        .strip_prefix("lavfi=[")
        .and_then(|f| f.strip_suffix(']'))
        .unwrap();
    let (day_range, _) = loudness("");
    let (range, _) = loudness(&format!("{inner},"));
    assert!(
        day_range > 15.0,
        "the test sound is a talk beside an explosion: {day_range} LU"
    );
    assert!(range < day_range / 2.0, "{day_range} LU -> {range} LU");
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    p.set_night_mode(true).unwrap();
    assert!(
        p.property("af").is_some_and(|f| f.contains("dynaudnorm")),
        "{:?}",
        p.property("af")
    );
    p.set_night_mode(false).unwrap();
    assert_eq!(p.property("af").as_deref().unwrap_or(""), "");
}

#[test]
fn what_comes_of_a_stream_is_written_while_it_plays_and_its_end_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_loaded(Duration::from_secs(10)).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    // From its start, as it comes: finished when asked, whole, and nobody's any more.
    let start = dir.path().join("start.mkv");
    wait_until("its start to be held", || p.holds(0.0));
    p.write_coming(&start, 0.0).unwrap();
    wait_until("all of it to be here", || all_here(&p));
    p.stop_writing().unwrap();
    let long = |path: &Path| {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "format=duration"])
            .args(["-of", "csv=p=0"])
            .arg(path)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        said.trim().parse::<f64>().expect(&said)
    };
    assert!((long(&start) - 6.0).abs() < 0.3, "{}", long(&start));
    std::fs::remove_file(&start).unwrap();
    // The end alone, from the first whole picture after the place asked for.
    let end = dir.path().join("end.mkv");
    p.write_coming(&end, 3.0).unwrap();
    p.stop_writing().unwrap();
    let end = long(&end);
    assert!((0.5..4.0).contains(&end), "{end}");
    // Playing went on.
    let at = p.state().position.unwrap();
    wait_until("it to go on", || {
        p.state().position.unwrap_or(0.0) > at + 0.2
    });
}

/// The whole of what is playing is here, to its end.
fn all_here(p: &Player) -> bool {
    p.property("demuxer-cache-state")
        .is_some_and(|s| s.contains("\"eof-cached\":true"))
}

#[test]
fn a_slow_streams_opening_is_written_from_its_first_picture() {
    // Written the moment it played, the opening lacked what was here already, its key frame with it (2026-12-26).
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    p.load(&slowly(clip(dir.path()), 1.5), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    wait_until("its start to be held", || p.holds(0.0));
    let start = dir.path().join("start.mkv");
    p.write_coming(&start, 0.0).unwrap();
    wait_until("all of it to be here", || all_here(&p));
    p.stop_writing().unwrap();
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v", "-count_packets"])
        .args(["-show_entries", "stream=nb_read_packets", "-of", "csv=p=0"])
        .arg(&start)
        .output()
        .unwrap();
    let pictures: u32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert_eq!(pictures, 150);
}

/// The clip from a server at a share of the speed it plays at, on a port of its own.
fn slowly(file: PathBuf, share: f64) -> String {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/clip.mkv", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for client in server.incoming() {
            let (Ok(mut client), Ok(bytes)) = (client, std::fs::read(&file)) else {
                return;
            };
            std::thread::spawn(move || {
                let _ = client.read(&mut [0; 4096]);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let step = (bytes.len() as f64 / 6.0 * share / 20.0) as usize;
                let mut sent = client.write_all(head.as_bytes());
                for part in bytes.chunks(step.max(1)) {
                    if sent.is_err() {
                        return;
                    }
                    sent = client.write_all(part);
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
        }
    });
    address
}

/// Twenty seconds of film from a server that sends no more than `here` hundredths of it: a test that needs a film to run
/// out says when, whatever the speed of the machine it runs on.
fn as_far_as(dir: &Path, here: std::sync::Arc<std::sync::atomic::AtomicUsize>) -> String {
    use std::io::{Read, Write};
    let file = dir.join("twenty.ts");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=320x180:rate=25:duration=20")
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "25"])
        .args(["-b:v", "400k", "-minrate", "400k", "-maxrate", "400k"])
        .args(["-bufsize", "100k", "-nal-hrd", "cbr", "-f", "mpegts"])
        .arg(&file)
        .status();
    assert!(made.expect("FFmpeg must be on PATH").success());
    let bytes = std::fs::read(&file).unwrap();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/twenty.ts", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for client in server.incoming() {
            let (Ok(mut client), bytes, here) = (client, bytes.clone(), here.clone()) else {
                return;
            };
            std::thread::spawn(move || {
                let _ = client.read(&mut [0; 4096]);
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", bytes.len());
                let (mut sent, mut at) = (client.write_all(head.as_bytes()), 0);
                while sent.is_ok() && at < bytes.len() {
                    let to = bytes.len() * here.load(std::sync::atomic::Ordering::SeqCst) / 100;
                    if to > at {
                        sent = client.write_all(&bytes[at..to]);
                        at = to;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            });
        }
    });
    address
}

#[test]
fn a_film_that_keeps_stopping_gathers_more_before_it_plays_on() {
    let dir = tempfile::tempdir().unwrap();
    let p = player();
    // A quarter of it, five seconds: past where a stop still counts as the opening's own.
    let here = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(25));
    let more = |to| here.store(to, std::sync::atomic::Ordering::SeqCst);
    p.load(&as_far_as(dir.path(), here.clone()), None).unwrap();
    p.wait_first_frame(Duration::from_secs(20)).unwrap();
    let gathers = || p.property("cache-pause-wait").and_then(|w| w.parse().ok());
    wait_until("it to stop", || p.state().stall.is_some());
    // Stopped long enough to be a stop: it is looked at a few times a second.
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(
        (gathers(), p.state().stall.unwrap().again),
        (Some(1.0), false)
    );
    more(40);
    wait_until("it to play on", || p.state().stall.is_none());
    wait_until("it to stop again", || p.state().stall.is_some());
    wait_until("it to be known as one that keeps stopping", || {
        p.state().stall.is_some_and(|s| s.again)
    });
    assert_eq!(gathers(), Some(2.0));
    // The next one opened starts afresh.
    p.load(clip(dir.path()).to_str().unwrap(), None).unwrap();
    p.wait_first_frame(Duration::from_secs(10)).unwrap();
    assert_eq!(gathers(), Some(1.0));
}
