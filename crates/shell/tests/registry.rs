//! ADR-0060 against a scratch subtree of HKCU: what registration writes, that removing it leaves the registry exactly
//! as it was, and that a key or value another app holds is never touched (Phase 21 E1).

use sinephile_shell::{
    reg, register, status, thumbnail_manifest, unregister, user_manifest, Choices, Hive, Root,
};

const EXE: &str = r"D:\Apps\sin-e-phile\sin-e-phile.exe";
const ALL: Choices = Choices {
    menu: true,
    open_with: true,
    links: true,
    start_with_windows: true,
    thumbnails: true,
};
const DLL: &str = r"D:\Apps\sin-e-phile\sinephile_shell_ext.dll";
const INDEX: &str = r"D:\Apps\sin-e-phile\data\shell\thumbnails.tsv";

/// Every switch on: the user manifest and the thumbnail provider's.
fn everything() -> Vec<sinephile_shell::Entry> {
    let mut m = user_manifest(EXE, ALL);
    m.extend(thumbnail_manifest(
        DLL,
        INDEX,
        &[(
            ".mkv".into(),
            "{9DBD2C50-62AD-11D0-B806-00C04FD706EC}".into(),
        )],
    ));
    m
}

/// A scratch root, deleted (with everything under it) when the test ends, pass or fail.
struct Scratch(Root);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root = Root::scratch(&format!("{name}-{}", std::process::id()));
        reg::delete_tree(Hive::CurrentUser, &root.prefix).unwrap();
        reg::create_path(Hive::CurrentUser, &root.prefix).unwrap();
        Scratch(root)
    }

    fn at(&self, path: &str) -> String {
        format!(r"{}\{path}", self.0.prefix)
    }

    /// Another app's key and value, as if it were there before.
    fn put(&self, key: &str, name: &str, value: &str) {
        reg::create_path(Hive::CurrentUser, &self.at(key)).unwrap();
        reg::write(Hive::CurrentUser, &self.at(key), name, value).unwrap();
    }

    fn get(&self, key: &str, name: &str) -> Option<String> {
        reg::read(Hive::CurrentUser, &self.at(key), name).unwrap()
    }

    fn snapshot(&self) -> Vec<String> {
        reg::subtree(Hive::CurrentUser, &self.0.prefix).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = reg::delete_tree(Hive::CurrentUser, &self.0.prefix);
    }
}

/// What a PC typically has before the app: a video type's class, the Run key with another program in it, and
/// RegisteredApplications with another app.
fn a_typical_pc(s: &Scratch) {
    s.put(r"Software\Classes\.mkv", "", "mkvfile");
    s.put(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        "OtherSync",
        r"C:\Other\sync.exe",
    );
    s.put(
        r"Software\RegisteredApplications",
        "Other Player",
        r"Software\Other\Capabilities",
    );
}

#[test]
fn registering_writes_the_manifest_and_removing_leaves_the_registry_as_it_was() {
    let s = Scratch::new("roundtrip");
    a_typical_pc(&s);
    let before = s.snapshot();

    let report = register(&s.0, &everything(), EXE).unwrap();
    assert!(report.kept.is_empty(), "{:?}", report.kept);
    // The thumbnail provider: its class, out of process isolation, each video type pointing at it, and its settings.
    let class = r"Software\Classes\CLSID\{3D48F63F-D5BD-4C28-B6AF-E2D07B51D7A9}";
    assert_eq!(
        s.get(&format!(r"{class}\InProcServer32"), "").as_deref(),
        Some(DLL)
    );
    assert_eq!(
        s.get(&format!(r"{class}\InProcServer32"), "ThreadingModel")
            .as_deref(),
        Some("Apartment")
    );
    assert_eq!(
        reg::read_dword(Hive::CurrentUser, &s.at(class), "DisableProcessIsolation").unwrap(),
        Some(1)
    );
    assert_eq!(
        s.get(
            r"Software\Classes\.mov\ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}",
            ""
        )
        .as_deref(),
        Some("{3D48F63F-D5BD-4C28-B6AF-E2D07B51D7A9}")
    );
    assert_eq!(
        s.get(r"Software\sin-e-phile\Shell\Thumbnails", "Chain")
            .as_deref(),
        Some(".mkv={9DBD2C50-62AD-11D0-B806-00C04FD706EC}")
    );
    let play = r"Software\Classes\SystemFileAssociations\.webm\shell\sin-e-phile.play";
    assert_eq!(s.get(play, "").as_deref(), Some("Play in sin-e-phile"));
    assert_eq!(
        s.get(&format!(r"{play}\command"), "").as_deref(),
        Some(r#""D:\Apps\sin-e-phile\sin-e-phile.exe" --play "%1""#)
    );
    assert_eq!(
        s.get(
            r"Software\Classes\.mp4\OpenWithProgids",
            "sin-e-phile.video"
        )
        .as_deref(),
        Some("")
    );
    assert_eq!(
        s.get(
            r"Software\sin-e-phile\Capabilities\UrlAssociations",
            "magnet"
        )
        .as_deref(),
        Some("sin-e-phile.magnet")
    );
    assert_eq!(
        s.get(r"Software\Classes\magnet", "URL Protocol").as_deref(),
        Some("")
    );
    assert_eq!(
        s.get(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "sin-e-phile"
        )
        .as_deref(),
        Some(r#""D:\Apps\sin-e-phile\sin-e-phile.exe" --minimized"#)
    );
    assert_eq!(
        s.get(r"Software\Classes\.mkv", "").as_deref(),
        Some("mkvfile"),
        "another app's value untouched"
    );
    let st = status(&s.0, EXE).unwrap();
    assert_eq!(
        (st.choices, st.other_copy, st.links_held_elsewhere),
        (ALL, None, false)
    );

    unregister(&s.0).unwrap();
    assert_eq!(
        s.snapshot(),
        before,
        "removal leaves exactly what was there"
    );
    assert_eq!(status(&s.0, EXE).unwrap().choices, Choices::default());
}

#[test]
fn a_key_or_value_another_app_holds_is_never_taken() {
    let s = Scratch::new("held");
    a_typical_pc(&s);
    // Another app already opens magnet: links, and has a value named like the app's in Run.
    s.put(r"Software\Classes\magnet", "URL Protocol", "");
    s.put(
        r"Software\Classes\magnet\shell\open\command",
        "",
        r#""C:\Other\client.exe" "%1""#,
    );
    s.put(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        "sin-e-phile",
        r"C:\Elsewhere\old.exe",
    );
    // Another app gave this user its own thumbnail provider for .avi.
    s.put(
        r"Software\Classes\.avi\ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}",
        "",
        "{11111111-2222-3333-4444-555555555555}",
    );
    let before = s.snapshot();

    let report = register(&s.0, &everything(), EXE).unwrap();
    assert_eq!(report.kept.len(), 5, "{:?}", report.kept);
    assert_eq!(
        s.get(
            r"Software\Classes\.avi\ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}",
            ""
        )
        .as_deref(),
        Some("{11111111-2222-3333-4444-555555555555}"),
        "another app's thumbnail provider is kept"
    );
    assert_eq!(
        s.get(r"Software\Classes\magnet\shell\open\command", "")
            .as_deref(),
        Some(r#""C:\Other\client.exe" "%1""#)
    );
    assert_eq!(
        s.get(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "sin-e-phile"
        )
        .as_deref(),
        Some(r"C:\Elsewhere\old.exe")
    );
    // Still a candidate: Windows' default apps can offer it.
    assert_eq!(
        s.get(
            r"Software\sin-e-phile\Capabilities\UrlAssociations",
            "magnet"
        )
        .as_deref(),
        Some("sin-e-phile.magnet")
    );
    assert!(status(&s.0, EXE).unwrap().links_held_elsewhere);

    unregister(&s.0).unwrap();
    assert_eq!(s.snapshot(), before);
}

#[test]
fn what_another_app_adds_inside_a_shared_key_after_registering_stays() {
    let s = Scratch::new("shared");
    let before_any = s.snapshot();
    register(&s.0, &everything(), EXE).unwrap();
    // The app created .avi's OpenWithProgids; another player adds itself there afterwards.
    s.put(r"Software\Classes\.avi\OpenWithProgids", "Other.avi", "");
    unregister(&s.0).unwrap();
    assert_eq!(
        s.get(r"Software\Classes\.avi\OpenWithProgids", "Other.avi")
            .as_deref(),
        Some("")
    );
    assert_eq!(
        s.get(
            r"Software\Classes\.avi\OpenWithProgids",
            "sin-e-phile.video"
        ),
        None
    );
    // Everything else the app created is gone: what is left is the other app's value and the keys holding it.
    let left: Vec<String> = s
        .snapshot()
        .into_iter()
        .filter(|l| !before_any.contains(l))
        .collect();
    let p = &s.0.prefix;
    assert_eq!(
        left,
        vec![
            format!(r"{p}\Software"),
            format!(r"{p}\Software\Classes"),
            format!(r"{p}\Software\Classes\.avi"),
            format!(r"{p}\Software\Classes\.avi\OpenWithProgids"),
            format!("{p}\\Software\\Classes\\.avi\\OpenWithProgids\tOther.avi="),
        ]
    );
}

#[test]
fn registering_twice_is_registering_once_and_fewer_choices_take_the_rest_back() {
    let s = Scratch::new("again");
    a_typical_pc(&s);
    let before = s.snapshot();
    register(&s.0, &everything(), EXE).unwrap();
    let once = s.snapshot();
    register(&s.0, &everything(), EXE).unwrap();
    assert_eq!(s.snapshot(), once);

    let menu_only = Choices {
        menu: true,
        ..Choices::default()
    };
    register(&s.0, &user_manifest(EXE, menu_only), EXE).unwrap();
    assert_eq!(status(&s.0, EXE).unwrap().choices, menu_only);
    assert_eq!(s.get(r"Software\Classes\sin-e-phile.video", ""), None);
    assert_eq!(
        s.get(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "sin-e-phile"
        ),
        None
    );
    unregister(&s.0).unwrap();
    assert_eq!(s.snapshot(), before);
}

#[test]
fn a_registration_that_fails_part_way_takes_back_what_it_wrote() {
    let s = Scratch::new("partway");
    a_typical_pc(&s);
    let before = s.snapshot();
    let mut manifest = user_manifest(EXE, ALL);
    // A key name over Windows' 255 characters: the write fails after most of the manifest is in.
    let n = manifest.len();
    manifest.insert(
        n - 1,
        sinephile_shell::Entry {
            key: format!(r"Software\sin-e-phile\{}", "x".repeat(300)),
            name: String::new(),
            value: "never".into(),
            dword: false,
            unless_held: None,
        },
    );
    assert!(register(&s.0, &manifest, EXE).is_err());
    assert_eq!(s.snapshot(), before, "nothing half registered");
}

#[test]
fn looking_at_a_machine_key_asks_only_to_read() {
    // A standard account cannot write under HKLM: asking to was what made "does another app hold magnet:?" fail with
    // access denied on the development machine (seen there; an administrator's CI runner passes either way).
    assert!(reg::exists(
        Hive::LocalMachine,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion"
    )
    .unwrap());
    assert!(reg::read(
        Hive::LocalMachine,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion",
        "ProgramFilesDir"
    )
    .unwrap()
    .is_some());
}

#[test]
fn a_moved_copy_is_noticed() {
    let s = Scratch::new("moved");
    register(&s.0, &everything(), EXE).unwrap();
    let st = status(&s.0, r"E:\Portable\sin-e-phile\sin-e-phile.exe").unwrap();
    assert_eq!(st.other_copy.as_deref(), Some(EXE));
    unregister(&s.0).unwrap();
}
