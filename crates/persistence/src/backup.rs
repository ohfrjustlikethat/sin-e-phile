//! Back up and restore (Phase 20, Appendix F, I58): one file of every profile, with its history, ratings, watchlist,
//! lists, tags and settings (each a [`ProfileArchive`], keyed by external ids so it travels between installations),
//! never the catalogue (rebuilt from public datasets) and never a secret (keys and PINs are wrapped for this machine
//! alone). A copy is kept daily, the newest [`KEEP`]; and the database is checked at launch ([`crate::Db::quick_check`]).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::archive::{ArchiveError, Archiver, ImportSummary, ProfileArchive};
use crate::db::Db;
use crate::repositories::{NewProfile, ProfileRepository};

/// The backup file's own version (each profile's archive carries its own too).
pub const BACKUP_VERSION: u32 = 1;
/// Daily copies kept.
pub const KEEP: usize = 7;
/// A daily copy's name: `sinephile-backup-2026-12-25.json`.
pub const PREFIX: &str = "sinephile-backup-";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileBackup {
    pub name: String,
    pub avatar_colour: Option<String>,
    pub is_kids: bool,
    pub kids_limit: Option<String>,
    pub archive: ProfileArchive,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    pub version: u32,
    pub made_at: String,
    pub profiles: Vec<ProfileBackup>,
}

/// Everything worth keeping, every profile.
pub async fn make(db: &Db, made_at: &str) -> Result<Backup, ArchiveError> {
    let mut profiles = Vec::new();
    for p in ProfileRepository::new(db).all().await? {
        let archive = Archiver::new(db).export(&p.name).await?;
        profiles.push(ProfileBackup {
            name: p.name,
            avatar_colour: p.avatar_colour,
            is_kids: p.is_kids,
            kids_limit: p.kids_limit,
            archive,
        });
    }
    Ok(Backup {
        version: BACKUP_VERSION,
        made_at: made_at.to_string(),
        profiles,
    })
}

/// Restore a backup: each profile by name, made if this installation has none by that name, and its archive added to
/// what is there (nothing here is removed or overwritten by an older choice). What each profile received.
pub async fn restore(
    db: &Db,
    backup: &Backup,
) -> Result<Vec<(String, ImportSummary)>, ArchiveError> {
    if backup.version > BACKUP_VERSION {
        return Err(ArchiveError::UnknownVersion {
            found: backup.version,
        });
    }
    let profiles = ProfileRepository::new(db);
    let mut out = Vec::new();
    for p in &backup.profiles {
        let id = match profiles
            .all()
            .await?
            .into_iter()
            .find(|x| x.name.eq_ignore_ascii_case(&p.name))
        {
            Some(existing) => existing.id,
            None => {
                profiles
                    .create_with(&NewProfile {
                        name: &p.name,
                        avatar_colour: p.avatar_colour.as_deref(),
                        is_kids: p.is_kids,
                        kids_limit: p.kids_limit.as_deref(),
                    })
                    .await?
            }
        };
        out.push((
            p.name.clone(),
            Archiver::new(db).import(id, &p.archive).await?,
        ));
    }
    Ok(out)
}

/// Write a backup, whole or not at all (a temporary file renamed into place).
pub fn write(path: &Path, backup: &Backup) -> Result<(), ArchiveError> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(backup)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn read(path: &Path) -> Result<Backup, ArchiveError> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

/// The daily copies in `dir`, newest first: (file, its day, its size in bytes).
pub fn copies(dir: &Path) -> Vec<(PathBuf, String, u64)> {
    let mut v: Vec<(PathBuf, String, u64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let day = name
                .strip_prefix(PREFIX)?
                .strip_suffix(".json")?
                .to_string();
            (day.len() == 10).then(|| (e.path(), day, e.metadata().map(|m| m.len()).unwrap_or(0)))
        })
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

/// Today's copy in `dir`, unless there is one already; then only the newest [`KEEP`] stay. The copy written, if any.
pub async fn daily(
    db: &Db,
    dir: &Path,
    today: &str,
    made_at: &str,
) -> Result<Option<PathBuf>, ArchiveError> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{PREFIX}{today}.json"));
    let wrote = if path.exists() {
        None
    } else {
        write(&path, &make(db, made_at).await?)?;
        Some(path)
    };
    for (old, ..) in copies(dir).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old);
    }
    Ok(wrote)
}
