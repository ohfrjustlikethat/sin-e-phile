//! Appendix F, I18 on Windows: the display request sets and clears (what `powercfg /requests` lists under DISPLAY). And
//! Phase 25's: the PC kept from sleeping while a channel is recorded, and woken for the next recording.

#[cfg(windows)]
#[test]
fn the_requests_set_and_clear() {
    use sinephile_desktop::win::KeepAwake;
    for r in [KeepAwake::display(), KeepAwake::system()] {
        let mut r = r.expect("a power request");
        assert!(!r.is_set());
        r.keep_awake(true).expect("set");
        assert!(r.is_set());
        r.keep_awake(true).expect("set again is free");
        r.keep_awake(false).expect("clear");
        assert!(!r.is_set());
    }
}

/// That it wakes a PC is not for a test to try; that Windows takes the moment, and lets go of it, is.
#[cfg(windows)]
#[test]
fn the_alarm_is_set_moved_and_let_go() {
    let alarm = sinephile_desktop::win::Alarm::new().expect("a timer");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock")
        .as_secs() as i64;
    alarm.set(Some(now + 86_400)).expect("tomorrow");
    alarm.set(Some(now + 3_600)).expect("sooner");
    alarm.set(None).expect("not at all");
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
