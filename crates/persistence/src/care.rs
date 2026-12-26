//! Appendix F, I65: when the database's own check runs. `PRAGMA quick_check` reads the whole file (26 to 28 s for the
//! 3.9 GB development catalogue, Phase 22's baseline), so it runs weekly rather than at every launch; what it found is
//! kept, so System status always has an answer.

/// How often the check runs.
pub const CHECK_EVERY_DAYS: i64 = 7;

/// The setting holding when the check last ran (`2026-12-25T10:00:00Z`).
pub const CHECKED_AT: &str = "db.checked_at";
/// The setting holding what it found, one line per problem; empty when the database was sound.
pub const CHECK_FOUND: &str = "db.check_found";

/// Whether the check is due: never run, run a week or more ago, or a stored time that cannot be read (or that lies in
/// the future, a clock set back).
pub fn check_due(last: Option<&str>, now: &str) -> bool {
    let (Some(last), Some(now)) = (
        last.and_then(crate::time::secs_of),
        crate::time::secs_of(now),
    ) else {
        return true;
    };
    now < last || now - last >= CHECK_EVERY_DAYS * 86_400
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_runs_weekly() {
        let now = "2026-12-25T10:00:00Z";
        assert!(check_due(None, now), "never run");
        assert!(
            !check_due(Some("2026-12-20T10:00:00Z"), now),
            "five days ago"
        );
        assert!(check_due(Some("2026-12-18T10:00:00Z"), now), "a week ago");
        assert!(check_due(Some("not a time"), now));
        assert!(
            check_due(Some("2027-01-01T00:00:00Z"), now),
            "a clock set back"
        );
    }
}
