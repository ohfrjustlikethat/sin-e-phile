//! Appendix F, I20: asking whether the sound output is held by another app answers, and quickly, on any machine.
//! With a device free it is `Some(false)`; with none at all (a CI runner) `None`. The busy case needs the device held
//! (`examples/hold_audio.rs`), measured by hand: docs/eval-results.md, Phase 22, I20.

#[cfg(windows)]
#[test]
fn the_question_answers_quickly_and_never_says_busy_for_a_free_device() {
    let started = std::time::Instant::now();
    let answer = sinephile_desktop::win::audio_busy(None);
    let ms = started.elapsed().as_millis();
    assert_ne!(answer, Some(true), "nothing here holds the device");
    assert!(ms < 500, "{ms} ms: it is asked before every film");
    assert_eq!(
        sinephile_desktop::win::audio_busy(Some("{0.0.0.00000000}.{no-such-device}")),
        None,
        "a device that is not there is not busy, only absent"
    );
}
