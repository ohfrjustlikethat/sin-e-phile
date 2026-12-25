//! What sin-e-phile writes into Windows, from one manifest, and how it takes it all back (ADR-0060).
//!
//! - [`user_manifest`] lists every value the app may write for the person's choices: Explorer's verbs, the app as a
//!   candidate for video files and `magnet:` links, and start with Windows.
//! - [`register`] writes it under a [`Root`] and records exactly what it created (keys, and values it added to keys
//!   that were already there). A value or key another app holds is never overwritten.
//! - [`unregister`] deletes exactly what the record says, and the record itself; nothing else. Settings' Remove from
//!   Windows, the uninstaller and the tests all run it.

pub mod args;
pub mod index;
pub mod reg;

use std::io::Error;

pub use reg::Hive;

/// The video types the app offers to open (SPEC.md Phase 21).
pub const VIDEO_TYPES: [&str; 5] = [".mkv", ".mp4", ".avi", ".mov", ".webm"];
/// The app's own keys, under `Software`.
pub const APP_KEY: &str = r"Software\sin-e-phile";
/// Where the record of what was written lives.
pub const RECORD_KEY: &str = r"Software\sin-e-phile\Shell";
const VIDEO_PROGID: &str = "sin-e-phile.video";
const LINK_PROGID: &str = "sin-e-phile.magnet";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const LINK_CLASS: &str = r"Software\Classes\magnet";

/// Where registration happens: the person's own hive, the machine's, or a scratch subtree for tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub hive: Hive,
    /// Prepended to every path ("" for the real hive).
    pub prefix: String,
    /// Whether a key another app registered machine-wide counts as held (HKCR merges HKLM under HKCU).
    pub check_machine: bool,
}

impl Root {
    /// The person's own hive (HKCU), per ADR-0060's per-user first.
    pub fn user() -> Root {
        Root {
            hive: Hive::CurrentUser,
            prefix: String::new(),
            check_machine: true,
        }
    }

    /// A scratch subtree of HKCU for tests: `Software\sin-e-phile-test-<name>`.
    pub fn scratch(name: &str) -> Root {
        Root {
            hive: Hive::CurrentUser,
            prefix: format!(r"Software\sin-e-phile-test-{name}"),
            check_machine: false,
        }
    }

    fn path(&self, p: &str) -> String {
        if self.prefix.is_empty() {
            p.to_string()
        } else {
            format!(r"{}\{p}", self.prefix)
        }
    }

    /// Whether some app holds `p`: here, or machine-wide when this root looks there.
    fn held(&self, p: &str, machine_too: bool) -> Result<bool, Error> {
        Ok(reg::exists(self.hive, &self.path(p))?
            || (machine_too && self.check_machine && reg::exists(Hive::LocalMachine, p)?))
    }
}

/// What the person turned on (Settings, Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Choices {
    /// "Play in sin-e-phile" and "Add to library" on video files in Explorer.
    pub menu: bool,
    /// The app offered for video files in Open with and Windows' default apps.
    pub open_with: bool,
    /// The app offered for `magnet:` links.
    pub links: bool,
    /// Start with Windows.
    pub start_with_windows: bool,
    /// Posters as Explorer thumbnails (crates/shell-ext; added by [`thumbnail_manifest`]).
    pub thumbnails: bool,
}

/// One value the app may write: `name` ("" for the key's default) at `key`, with `value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub name: String,
    pub value: String,
    /// A DWORD (`value` is its number) rather than a string.
    pub dword: bool,
    /// Written only if no app already holds this key.
    pub unless_held: Option<Held>,
}

/// A key another app may hold: a URL scheme's class (here or machine-wide), or a per-user thumbnail provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub key: String,
    /// Held machine-wide counts too (HKCR merges HKLM under HKCU).
    pub machine_too: bool,
}

fn entry(key: impl Into<String>, name: &str, value: impl Into<String>) -> Entry {
    Entry {
        key: key.into(),
        name: name.to_string(),
        value: value.into(),
        dword: false,
        unless_held: None,
    }
}

fn dword(key: impl Into<String>, name: &str, value: u32) -> Entry {
    let mut e = entry(key, name, value.to_string());
    e.dword = true;
    e
}

/// The thumbnail provider's class (crates/shell-ext's CLSID).
pub const THUMBNAILER: &str = "{3D48F63F-D5BD-4C28-B6AF-E2D07B51D7A9}";
/// The shell's key for a file type's thumbnail provider.
pub const THUMBNAIL_HANDLER: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";

/// The thumbnail provider a video type has now for this user (theirs, else the machine's), unless it is this app's:
/// recorded at registration as where the extension hands files it does not know (docs/specs/shell-extension.md).
pub fn current_thumbnailer(ext: &str) -> Option<String> {
    let key = format!(r"Software\Classes\{ext}\ShellEx\{THUMBNAIL_HANDLER}");
    // This user's first, then the machine's; this app's own (an earlier registration) is passed over, not stopped at.
    [Hive::CurrentUser, Hive::LocalMachine]
        .into_iter()
        .filter_map(|hive| reg::read(hive, &key, "").ok().flatten())
        .find(|clsid| !clsid.eq_ignore_ascii_case(THUMBNAILER))
}

/// The values for posters as Explorer thumbnails: the extension at `dll` (its class, out of process isolation,
/// because Windows' own video provider takes only a shell item), each video type's thumbnail key (unless this user
/// already has one), and where the index is and which provider each type had before (`chain`: ".mkv" to a CLSID).
pub fn thumbnail_manifest(dll: &str, index: &str, chain: &[(String, String)]) -> Vec<Entry> {
    let class = format!(r"Software\Classes\CLSID\{THUMBNAILER}");
    let mut out = vec![
        entry(&class, "", "sin-e-phile posters"),
        entry(format!(r"{class}\InProcServer32"), "", dll),
        entry(
            format!(r"{class}\InProcServer32"),
            "ThreadingModel",
            "Apartment",
        ),
        dword(&class, "DisableProcessIsolation", 1),
    ];
    for ext in VIDEO_TYPES {
        let key = format!(r"Software\Classes\{ext}\ShellEx\{THUMBNAIL_HANDLER}");
        let mut e = entry(&key, "", THUMBNAILER);
        e.unless_held = Some(Held {
            key: key.clone(),
            machine_too: false,
        });
        out.push(e);
    }
    let settings = format!(r"{APP_KEY}\Shell\Thumbnails");
    out.push(entry(&settings, "Index", index));
    let chain = chain
        .iter()
        .map(|(e, c)| format!("{e}={c}"))
        .collect::<Vec<_>>()
        .join(";");
    out.push(entry(&settings, "Chain", chain));
    out
}

/// Every value the app writes for `choices`, the app being at `exe`.
pub fn user_manifest(exe: &str, choices: Choices) -> Vec<Entry> {
    let run = |args: &str| format!("\"{exe}\" {args}");
    let icon = format!("\"{exe}\",0");
    let mut out = Vec::new();
    if choices.menu {
        for ext in VIDEO_TYPES {
            let base = format!(r"Software\Classes\SystemFileAssociations\{ext}\shell");
            out.push(entry(
                format!(r"{base}\sin-e-phile.play"),
                "",
                "Play in sin-e-phile",
            ));
            out.push(entry(
                format!(r"{base}\sin-e-phile.play"),
                "Icon",
                icon.clone(),
            ));
            out.push(entry(
                format!(r"{base}\sin-e-phile.play\command"),
                "",
                run("--play \"%1\""),
            ));
            out.push(entry(
                format!(r"{base}\sin-e-phile.add"),
                "",
                "Add to library",
            ));
            out.push(entry(
                format!(r"{base}\sin-e-phile.add"),
                "Icon",
                icon.clone(),
            ));
            out.push(entry(
                format!(r"{base}\sin-e-phile.add\command"),
                "",
                run("--add-to-library \"%1\""),
            ));
        }
    }
    let capabilities = format!(r"{APP_KEY}\Capabilities");
    if choices.open_with || choices.links {
        out.push(entry(&capabilities, "ApplicationName", "sin-e-phile"));
        out.push(entry(
            &capabilities,
            "ApplicationDescription",
            "Films and series: your library, streams and downloads",
        ));
        out.push(entry(
            r"Software\RegisteredApplications",
            "sin-e-phile",
            &capabilities,
        ));
    }
    if choices.open_with {
        let progid = format!(r"Software\Classes\{VIDEO_PROGID}");
        out.push(entry(&progid, "", "Video (sin-e-phile)"));
        out.push(entry(format!(r"{progid}\DefaultIcon"), "", icon.clone()));
        out.push(entry(
            format!(r"{progid}\shell\open\command"),
            "",
            run("--play \"%1\""),
        ));
        for ext in VIDEO_TYPES {
            out.push(entry(
                format!(r"Software\Classes\{ext}\OpenWithProgids"),
                VIDEO_PROGID,
                "",
            ));
            out.push(entry(
                format!(r"{capabilities}\FileAssociations"),
                ext,
                VIDEO_PROGID,
            ));
        }
    }
    if choices.links {
        let progid = format!(r"Software\Classes\{LINK_PROGID}");
        out.push(entry(&progid, "", "URL:Magnet link (sin-e-phile)"));
        out.push(entry(&progid, "URL Protocol", ""));
        out.push(entry(
            format!(r"{progid}\shell\open\command"),
            "",
            run("--open-link \"%1\""),
        ));
        out.push(entry(
            format!(r"{capabilities}\UrlAssociations"),
            "magnet",
            LINK_PROGID,
        ));
        // The scheme's own class key, only when no app has claimed it (ADR-0060: never take another app's).
        for (key, name, value) in [
            (LINK_CLASS.to_string(), "", "URL:magnet".to_string()),
            (LINK_CLASS.to_string(), "URL Protocol", String::new()),
            (
                format!(r"{LINK_CLASS}\shell\open\command"),
                "",
                run("--open-link \"%1\""),
            ),
        ] {
            let mut e = entry(key, name, value);
            e.unless_held = Some(Held {
                key: LINK_CLASS.to_string(),
                machine_too: true,
            });
            out.push(e);
        }
    }
    if choices.start_with_windows {
        out.push(entry(RUN_KEY, "sin-e-phile", run("--minimized")));
    }
    out
}

/// What one registration did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Values written.
    pub written: usize,
    /// Values left alone because another app holds them.
    pub kept: Vec<String>,
}

// The record: one line per thing created, `K\t<key>` or `V\t<key>\t<name>`, under RECORD_KEY's "Written".
fn read_record(root: &Root) -> Result<Vec<String>, Error> {
    Ok(reg::read(root.hive, &root.path(RECORD_KEY), "Written")?
        .map(|s| {
            s.lines()
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

/// Writes `manifest` under `root`, after taking back any earlier registration, and records what it created. If any
/// write fails, what was written so far is taken back before the error is returned: never half registered.
pub fn register(root: &Root, manifest: &[Entry], exe: &str) -> Result<Report, Error> {
    unregister(root)?;
    match write_all(root, manifest, exe) {
        Ok(report) => Ok(report),
        Err(error) => {
            unregister(root)?;
            Err(error)
        }
    }
}

fn write_all(root: &Root, manifest: &[Entry], exe: &str) -> Result<Report, Error> {
    let mut record: Vec<String> = Vec::new();
    let mut report = Report::default();
    // The record's own keys first, so a crash part-way still leaves a record that removes them.
    for k in reg::create_path(root.hive, &root.path(RECORD_KEY))? {
        if let Some(k) = unprefixed(root, &k) {
            record.push(format!("K\t{k}"));
        }
    }
    let mut ours: Vec<String> = Vec::new();
    for e in manifest {
        if let Some(held) = &e.unless_held {
            let claimed_by_us = ours.contains(&held.key);
            if !claimed_by_us && root.held(&held.key, held.machine_too)? {
                report.kept.push(format!(r"{}\{}", e.key, e.name));
                continue;
            }
        }
        for k in reg::create_path(root.hive, &root.path(&e.key))? {
            if let Some(k) = unprefixed(root, &k) {
                record.push(format!("K\t{k}"));
                ours.push(k);
            }
        }
        // Inside a key named for the app and created now, a value goes with the key's tree; anywhere else (a shared
        // key, even one created now) it is recorded on its own, and one already there is another app's.
        let in_our_tree = ours
            .iter()
            .any(|k| named_ours(k) && (e.key == *k || e.key.starts_with(&format!(r"{k}\"))));
        if !in_our_tree && reg::read(root.hive, &root.path(&e.key), &e.name)?.is_some() {
            report.kept.push(format!(r"{}\{}", e.key, e.name));
            continue;
        }
        if e.dword {
            reg::write_dword(
                root.hive,
                &root.path(&e.key),
                &e.name,
                e.value.parse().unwrap_or(0),
            )?;
        } else {
            reg::write(root.hive, &root.path(&e.key), &e.name, &e.value)?;
        }
        if !in_our_tree {
            record.push(format!("V\t{}\t{}", e.key, e.name));
        }
        report.written += 1;
        reg::write(
            root.hive,
            &root.path(RECORD_KEY),
            "Written",
            &record.join("\n"),
        )?;
    }
    reg::write(
        root.hive,
        &root.path(RECORD_KEY),
        "Written",
        &record.join("\n"),
    )?;
    reg::write(root.hive, &root.path(RECORD_KEY), "Exe", exe)?;
    Ok(report)
}

/// A created key's path without the root's prefix; None for the prefix itself or a key above it (a scratch root's
/// own keys belong to the test, not to the registration).
fn unprefixed(root: &Root, k: &str) -> Option<String> {
    if root.prefix.is_empty() {
        Some(k.to_string())
    } else {
        k.strip_prefix(&format!(r"{}\", root.prefix))
            .map(str::to_string)
    }
}

/// Whether a key is the app's by name (`sin-e-phile...` somewhere in its path): its whole tree is the app's to delete.
fn named_ours(key: &str) -> bool {
    key.split('\\').any(|part| part.starts_with("sin-e-phile"))
}

/// Deletes exactly what the record says was created, then the record. Returns how many things were removed.
pub fn unregister(root: &Root) -> Result<usize, Error> {
    let record = read_record(root)?;
    let mut keys: Vec<&str> = Vec::new();
    let mut removed = 0;
    for line in &record {
        let mut parts = line.split('\t');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("V"), Some(key), Some(name)) => {
                reg::delete_value(root.hive, &root.path(key), name)?;
                removed += 1;
            }
            (Some("K"), Some(key), None) => keys.push(key),
            _ => {}
        }
    }
    // Deepest first, so a parent is deleted after its children. A key named for the app goes with its tree; any other
    // key it created (`SystemFileAssociations\.mkv`, `OpenWithProgids`) goes only if nothing else was put in it since.
    keys.sort_by_key(|k| std::cmp::Reverse(k.matches('\\').count()));
    for key in keys {
        if named_ours(key) {
            reg::delete_tree(root.hive, &root.path(key))?;
            removed += 1;
        } else if reg::delete_if_empty(root.hive, &root.path(key))? {
            removed += 1;
        }
    }
    Ok(removed)
}

/// What is registered now, read back from Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub choices: Choices,
    /// The copy of the app the registration points at, when it is not this one (a moved portable folder).
    pub other_copy: Option<String>,
    /// `magnet:` links already go to another app; this one is a candidate the person can pick in Windows.
    pub links_held_elsewhere: bool,
}

/// What is registered under `root`, for the app at `exe`.
pub fn status(root: &Root, exe: &str) -> Result<Status, Error> {
    let record = read_record(root)?;
    let key = |k: &str| record.iter().any(|l| l == &format!("K\t{k}"));
    let choices = Choices {
        menu: key(r"Software\Classes\SystemFileAssociations\.mkv\shell\sin-e-phile.play"),
        open_with: key(&format!(r"Software\Classes\{VIDEO_PROGID}")),
        links: key(&format!(r"Software\Classes\{LINK_PROGID}")),
        start_with_windows: record
            .iter()
            .any(|l| l == &format!("V\t{RUN_KEY}\tsin-e-phile")),
        thumbnails: {
            let class = format!(r"Software\Classes\CLSID\{THUMBNAILER}\InProcServer32");
            record.iter().any(|l| *l == format!("V\t{class}\t"))
        },
    };
    let recorded = reg::read(root.hive, &root.path(RECORD_KEY), "Exe")?;
    let other_copy = recorded.filter(|r| !r.eq_ignore_ascii_case(exe));
    let links_held_elsewhere = choices.links && !key(LINK_CLASS);
    Ok(Status {
        choices,
        other_copy,
        links_held_elsewhere,
    })
}

/// Tells Explorer that associations changed, so menus and Open with refresh without a restart.
pub fn notify_explorer() {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    // SAFETY: SHCNE_ASSOCCHANGED takes no items.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
}
