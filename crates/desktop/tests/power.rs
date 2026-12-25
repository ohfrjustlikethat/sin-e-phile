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
