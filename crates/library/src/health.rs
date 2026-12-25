//! Appendix F, I27: library health. Three things a library gathers over years, found from what the scan already
//! knows: two copies of one film or episode (and which is the better), episodes missing from a season between ones
//! that are here, and files that will not play (FFprobe found no length or no picture in them).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use sinephile_persistence::repositories::{
    AcceptedFile, EpisodeRepository, LibraryRepository, LocalFile,
};
use sinephile_persistence::{Db, DbError};

/// Two or more copies of one title: the one to keep, and the rest, worst last.
#[derive(Debug, Clone, PartialEq)]
pub struct Duplicate {
    pub media_item_id: i64,
    /// An episode's series, season and number.
    pub place: Option<(i64, i64, i64)>,
    pub keep: LocalFile,
    pub others: Vec<LocalFile>,
}

/// Episodes of a season the catalogue has, between the first and last here, that no file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    pub series_id: i64,
    pub season: i64,
    pub missing: Vec<i64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Health {
    pub duplicates: Vec<Duplicate>,
    pub gaps: Vec<Gap>,
    pub unplayable: Vec<AcceptedFile>,
    /// Accepted files not yet probed: whether they play is not known until they are.
    pub unprobed: usize,
}

/// A copy in a few words: "4K · HEVC · 4.2 GB", or only what is known of it.
pub fn describe(f: &LocalFile) -> String {
    let picture = f.height.filter(|h| *h > 0).map(|h| match h {
        h if h >= 2000 => "4K".to_string(),
        h if h >= 1000 => "1080p".to_string(),
        h if h >= 700 => "720p".to_string(),
        h => format!("{h}p"),
    });
    let codec = f
        .video_codec
        .as_deref()
        .map(|c| match c.to_ascii_lowercase().as_str() {
            "hevc" | "h265" => "HEVC".to_string(),
            "h264" | "avc" => "H.264".to_string(),
            other => other.to_ascii_uppercase(),
        });
    let gb = f.size_bytes as f64 / 1_073_741_824.0;
    let size = if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", gb * 1024.0)
    };
    [picture, codec, Some(size)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// How good a video codec is at a given size, best highest; unknown lowest.
fn codec_rank(codec: Option<&str>) -> u8 {
    match codec.map(str::to_ascii_lowercase).as_deref() {
        Some("av1") => 4,
        Some("hevc" | "h265") => 3,
        Some("h264" | "avc") => 2,
        Some("vp9") => 2,
        Some(_) => 1,
        None => 0,
    }
}

/// Which copy is better: more pixels, then the better codec, then the larger file (more of the picture kept).
pub fn better(a: &LocalFile, b: &LocalFile) -> Ordering {
    let pixels = |f: &LocalFile| f.width.unwrap_or(0).saturating_mul(f.height.unwrap_or(0));
    pixels(a)
        .cmp(&pixels(b))
        .then(codec_rank(a.video_codec.as_deref()).cmp(&codec_rank(b.video_codec.as_deref())))
        .then(a.size_bytes.cmp(&b.size_bytes))
}

/// Probed, and found to have no length or no picture: it will not play as a film or episode. A file never probed is
/// not judged.
pub fn unplayable(f: &LocalFile) -> bool {
    f.probed && (f.duration_seconds.is_none_or(|d| d <= 0) || f.video_codec.is_none())
}

/// The report, from the accepted files and, for each season with an episode here, the episode numbers the catalogue
/// holds for it.
pub fn report(files: &[AcceptedFile], catalogue: &BTreeMap<(i64, i64), Vec<i64>>) -> Health {
    let mut by_title: BTreeMap<i64, Vec<&AcceptedFile>> = BTreeMap::new();
    for a in files {
        by_title.entry(a.media_item_id).or_default().push(a);
    }
    let duplicates = by_title
        .into_iter()
        .filter(|(_, copies)| copies.len() > 1)
        .map(|(media_item_id, copies)| {
            let mut copies: Vec<LocalFile> = copies.into_iter().map(|a| a.file.clone()).collect();
            copies.sort_by(|a, b| better(b, a).then(a.id.cmp(&b.id)));
            let place = files
                .iter()
                .find(|a| a.media_item_id == media_item_id)
                .and_then(|a| Some((a.series_id?, a.season?, a.episode?)));
            let keep = copies.remove(0);
            Duplicate {
                media_item_id,
                place,
                keep,
                others: copies,
            }
        })
        .collect();

    // What each season holds, a file of several episodes holding them all.
    let mut held: BTreeMap<(i64, i64), BTreeSet<i64>> = BTreeMap::new();
    for a in files {
        if let (Some(series), Some(season), Some(first)) = (a.series_id, a.season, a.episode) {
            held.entry((series, season))
                .or_default()
                .extend(first..first + a.covers.max(1));
        }
    }
    let gaps = held
        .into_iter()
        .filter_map(|((series_id, season), here)| {
            let (lo, hi) = (*here.first()?, *here.last()?);
            let missing: Vec<i64> = catalogue
                .get(&(series_id, season))?
                .iter()
                .copied()
                .filter(|n| *n > lo && *n < hi && !here.contains(n))
                .collect();
            (!missing.is_empty()).then_some(Gap {
                series_id,
                season,
                missing,
            })
        })
        .collect();

    let unplayable = files
        .iter()
        .filter(|a| unplayable(&a.file))
        .cloned()
        .collect();
    let unprobed = files.iter().filter(|a| !a.file.probed).count();
    Health {
        duplicates,
        gaps,
        unplayable,
        unprobed,
    }
}

/// The file `id` if it is a second copy of a title with a better copy here: the only files "Keep the better copy"
/// may remove. The kept copy, and the only copy of anything, never are.
pub fn second_copy(h: &Health, id: i64) -> Option<&LocalFile> {
    h.duplicates
        .iter()
        .flat_map(|d| d.others.iter())
        .find(|f| f.id == id)
}

/// The report for this library.
pub async fn check(db: &Db) -> Result<Health, DbError> {
    let files = LibraryRepository::new(db).accepted_files().await?;
    let episodes = EpisodeRepository::new(db);
    let seasons: BTreeSet<(i64, i64)> = files
        .iter()
        .filter_map(|a| Some((a.series_id?, a.season?)))
        .collect();
    let mut catalogue = BTreeMap::new();
    for (series, season) in seasons {
        let numbers = episodes
            .episodes_of(series, Some(season))
            .await?
            .into_iter()
            .filter_map(|e| e.episode_number)
            .collect();
        catalogue.insert((series, season), numbers);
    }
    Ok(report(&files, &catalogue))
}

/// Probe every accepted file not yet probed, so the report can say which will not play: a file that is there but
/// FFprobe cannot read is recorded as probed with nothing found. `done(n, of)` after each. Returns how many were
/// probed. FFprobe must be here (`crate::probe::ffprobe_version`): without it, every file would read as broken.
pub async fn probe_all(
    db: &Db,
    probe: crate::scan::Prober,
    done: &(dyn Fn(usize, usize) + Sync),
) -> Result<usize, DbError> {
    let repo = LibraryRepository::new(db);
    let waiting: Vec<LocalFile> = repo
        .accepted_files()
        .await?
        .into_iter()
        .map(|a| a.file)
        .filter(|f| !f.probed)
        .collect();
    let of = waiting.len();
    let mut probed = 0;
    for (n, f) in waiting.into_iter().enumerate() {
        let path = std::path::PathBuf::from(&f.path);
        let found = tokio::task::spawn_blocking(move || (path.exists(), probe(&path))).await;
        if let Ok((true, found)) = found {
            repo.set_probe(f.id, &found.unwrap_or_default()).await?;
            probed += 1;
        }
        done(n + 1, of);
    }
    Ok(probed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: i64, w: i64, h: i64, codec: &str, size: i64) -> LocalFile {
        LocalFile {
            id,
            folder_id: Some(1),
            path: format!(r"D:\Films\{id}.mkv"),
            size_bytes: size,
            modified_at: None,
            content_hash: None,
            duration_seconds: Some(5400),
            video_codec: Some(codec.into()),
            audio_codec: None,
            width: Some(w),
            height: Some(h),
            audio_languages: Vec::new(),
            container_title: None,
            probed: true,
            missing_since: None,
            ignored: false,
        }
    }

    fn accepted(f: LocalFile, item: i64, place: Option<(i64, i64, i64, i64)>) -> AcceptedFile {
        AcceptedFile {
            file: f,
            media_item_id: item,
            kind: if place.is_some() { "episode" } else { "film" }.into(),
            covers: place.map_or(1, |p| p.3),
            series_id: place.map(|p| p.0),
            season: place.map(|p| p.1),
            episode: place.map(|p| p.2),
        }
    }

    #[test]
    fn the_better_copy_has_more_picture_then_a_better_codec_then_more_bytes() {
        let sd = file(1, 720, 480, "h264", 9_000);
        let hd = file(2, 1920, 1080, "h264", 4_000);
        let hd_hevc = file(3, 1920, 1080, "hevc", 2_000);
        let hd_hevc_big = file(4, 1920, 1080, "hevc", 3_000);
        assert_eq!(better(&hd, &sd), Ordering::Greater, "pixels before size");
        assert_eq!(
            better(&hd_hevc, &hd),
            Ordering::Greater,
            "the codec before size"
        );
        assert_eq!(
            better(&hd_hevc_big, &hd_hevc),
            Ordering::Greater,
            "then the larger"
        );
    }

    #[test]
    fn a_copy_is_described_by_what_is_known_of_it() {
        assert_eq!(
            describe(&file(1, 3840, 2160, "hevc", 4_509_715_660)),
            "4K · HEVC · 4.2 GB"
        );
        assert_eq!(
            describe(&file(1, 1280, 720, "h264", 734_003_200)),
            "720p · H.264 · 700 MB"
        );
        let mut unknown = file(1, 0, 0, "x", 2_147_483_648);
        (unknown.height, unknown.video_codec) = (None, None);
        assert_eq!(describe(&unknown), "2.0 GB");
    }

    #[test]
    fn two_copies_of_a_film_keep_the_better() {
        let files = [
            accepted(file(1, 720, 480, "h264", 9_000), 7, None),
            accepted(file(2, 1920, 1080, "hevc", 2_000), 7, None),
            accepted(file(3, 1920, 1080, "h264", 2_000), 8, None),
        ];
        let h = report(&files, &BTreeMap::new());
        assert_eq!(h.duplicates.len(), 1, "one film twice; the other once");
        assert_eq!(
            (h.duplicates[0].keep.id, h.duplicates[0].others[0].id),
            (2, 1)
        );
        assert_eq!(
            second_copy(&h, 1).map(|f| f.id),
            Some(1),
            "the worse copy may go"
        );
        assert!(second_copy(&h, 2).is_none(), "the better copy stays");
        assert!(
            second_copy(&h, 3).is_none(),
            "and the only copy of another film"
        );
    }

    #[test]
    fn a_gap_is_between_episodes_here_and_a_double_file_fills_two() {
        let ep = |id, n, covers| {
            accepted(
                file(id, 1920, 1080, "h264", 1),
                100 + id,
                Some((50, 2, n, covers)),
            )
        };
        // Season 2 of 8: episodes 1, 2-3 (one file), 6 and 8 here.
        let files = [ep(1, 1, 1), ep(2, 2, 2), ep(3, 6, 1), ep(4, 8, 1)];
        let catalogue = BTreeMap::from([((50, 2), (1..=10).collect::<Vec<i64>>())]);
        let h = report(&files, &catalogue);
        assert_eq!(
            h.gaps,
            vec![Gap {
                series_id: 50,
                season: 2,
                missing: vec![4, 5, 7]
            }],
            "not 9 or 10, after the last"
        );
        assert!(h.duplicates.is_empty());
    }

    #[test]
    fn a_file_probed_with_no_length_or_picture_will_not_play() {
        let mut broken = file(1, 0, 0, "h264", 10);
        broken.duration_seconds = None;
        let mut sound_only = file(2, 0, 0, "h264", 10);
        sound_only.video_codec = None;
        let mut never_probed = file(3, 0, 0, "h264", 10);
        (never_probed.probed, never_probed.duration_seconds) = (false, None);
        let fine = file(4, 1920, 1080, "h264", 10);
        let files: Vec<_> = [broken, sound_only, never_probed, fine]
            .into_iter()
            .enumerate()
            .map(|(i, f)| accepted(f, i as i64, None))
            .collect();
        let ids: Vec<i64> = report(&files, &BTreeMap::new())
            .unplayable
            .iter()
            .map(|a| a.file.id)
            .collect();
        assert_eq!(ids, vec![1, 2]);
    }
}
