//! Appendix F, I27: a duplicate the user chose to remove goes to the Recycle Bin.
#![cfg(windows)]

use sinephile_desktop::win::recycle;

#[test]
fn a_file_that_is_not_there_is_an_error_not_a_dialog() {
    let dir = tempfile::tempdir().unwrap();
    assert!(recycle(&dir.path().join("never written.mkv")).is_err());
}

/// Only on CI: the Recycle Bin on a developer's PC is theirs, and a test should not fill it. GitHub sets `CI`.
#[test]
fn a_file_goes_to_the_recycle_bin() {
    if std::env::var_os("CI").is_none() {
        eprintln!("only on CI: this machine's Recycle Bin is not the test's to fill");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Tabu (1931).sd.mkv");
    std::fs::write(&file, b"a worse copy").unwrap();
    let kept = dir.path().join("Tabu (1931).mkv");
    std::fs::write(&kept, b"the better copy").unwrap();
    recycle(&file).unwrap();
    assert!(!file.exists(), "gone from its folder");
    assert!(kept.exists(), "and nothing else");
}
