//! Appendix F, I65: when the database's own check runs. `PRAGMA quick_check` reads the whole file (26 to 28 s for the
//! 3.9 GB development catalogue, Phase 22's baseline), so it runs weekly rather than at every launch; what it found is
//! kept, so System status always has an answer.

/// How often the check runs.
pub const CHECK_EVERY_DAYS: i64 = 7;

/// The setting holding when the check last ran (`2026-12-25T10:00:00Z`).
pub const CHECKED_AT: &str = "db.checked_at";
/// The setting holding what it found, one line per problem; empty when the database was sound.
pub const CHECK_FOUND: &str = "db.check_found";

/// The setting holding what the planner's statistics were last counted for: the schema's version and when
/// (`53 2026-12-27T10:00:00Z`).
pub const COUNTED: &str = "db.counted";

/// What to keep in [`COUNTED`] once they are counted.
pub fn counted(schema: i64, now: &str) -> String {
    format!("{schema} {now}")
}

/// Whether `Db::count_for_plans` is due: weekly, and when the schema has changed since (a new index has no statistics).
pub fn count_due(last: Option<&str>, schema: i64, now: &str) -> bool {
    match last.and_then(|l| l.split_once(' ')) {
        Some((of, at)) => of.parse() != Ok(schema) || check_due(Some(at), now),
        None => true,
    }
}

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
    fn the_statistics_are_counted_weekly_and_for_a_new_schema() {
        let now = "2026-12-25T10:00:00Z";
        let then = counted(53, "2026-12-20T10:00:00Z");
        assert!(!count_due(Some(&then), 53, now), "five days ago");
        assert!(count_due(Some(&then), 54, now), "an update's new index");
        let then = counted(53, "2026-12-18T10:00:00Z");
        assert!(count_due(Some(&then), 53, now), "a week ago");
        assert!(count_due(None, 53, now), "never");
        assert!(count_due(Some("53"), 53, now), "not what is kept");
    }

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
