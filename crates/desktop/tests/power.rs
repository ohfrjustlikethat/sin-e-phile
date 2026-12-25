//! Appendix F, I18 on Windows: the display request sets and clears (what `powercfg /requests` lists under DISPLAY).

#[cfg(windows)]
#[test]
fn the_display_request_sets_and_clears() {
    let mut r = sinephile_desktop::win::DisplayRequest::new().expect("a power request");
    assert!(!r.is_set());
    r.keep_awake(true).expect("set");
    assert!(r.is_set());
    r.keep_awake(true).expect("set again is free");
    r.keep_awake(false).expect("clear");
    assert!(!r.is_set());
}

/// Appendix F, I17: Windows' active sound outputs, each with an id and a name (none on a machine without audio).
#[cfg(windows)]
#[test]
fn the_sound_outputs_have_ids_and_names() {
    let outputs = sinephile_desktop::win::audio_outputs().expect("the audio device list");
    for (id, name) in &outputs {
        assert!(id.starts_with('{'), "an endpoint id: {id}");
        assert!(!name.is_empty());
    }
    eprintln!("{} sound output(s)", outputs.len());
}
