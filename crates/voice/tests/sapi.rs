//! Windows' own speech, round trip: its desktop voice says a search into a WAV, and its recogniser reads it back
//! (synthetic speech; docs/specs/voice-search.md, section 4). A machine with no recogniser (some CI images) says so
//! and stops: the voice key is not shown there either.

#[cfg(windows)]
#[test]
fn a_spoken_search_is_heard_back() {
    use sinephile_voice::{clean, sapi};
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    let Some(name) = sapi::recognizer() else {
        eprintln!("no Windows speech recogniser here; nothing to test");
        return;
    };
    eprintln!("recogniser: {name}");
    let dir = std::env::temp_dir().join(format!("sinephile-voice-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("said.wav");
    sapi::speak_to_file("search for the seventh seal", &wav).expect("speak");
    let mut hypotheses = Vec::new();
    let heard = sapi::listen(
        sapi::Source::File(&wav),
        Duration::from_secs(20),
        &AtomicBool::new(false),
        &[],
        |h| hypotheses.push(h.to_string()),
    )
    .expect("listen");
    std::fs::remove_dir_all(&dir).unwrap();
    let heard = heard.expect("something was heard");
    eprintln!("heard {heard:?} after {} hypotheses", hypotheses.len());
    let query = clean::query_from(&heard);
    assert!(
        clean::word_error_rate("the seventh seal", &query) <= 1.0 / 3.0,
        "{query:?}"
    );
}
