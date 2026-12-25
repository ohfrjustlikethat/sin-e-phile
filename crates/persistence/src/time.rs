//! Times as the app stores them: `2026-12-25T10:00:00Z`, UTC to the second, so they sort as text. Shared by every
//! crate that writes a time it later compares (Playable now's refresh, the sources' answers, the lists' views).

/// Seconds since 1970 as `2026-12-25T10:00:00Z`.
pub fn iso_of(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// `2026-12-25T10:00:00Z` as seconds since 1970; None for anything else.
pub fn secs_of(iso: &str) -> Option<i64> {
    let (date, time) = iso.strip_suffix('Z')?.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3_600 + mm * 60 + ss)
}

/// Any of the app's stored times, or a service's, as seconds since 1970: `2026-12-25T10:00:00Z`, with fractions of a
/// second (`…:00.000Z`) or an offset of `+00:00`, and the database's own `2026-12-25 10:00:00` (UTC).
pub fn secs_of_any(text: &str) -> Option<i64> {
    let t = text.trim();
    let (date, rest) = t.get(..10).zip(t.get(10..))?;
    let rest = rest.trim_start_matches(['T', ' ']);
    let clock = rest.get(..8).unwrap_or(rest);
    if clock.len() < 8 {
        return secs_of(&format!("{date}T00:00:00Z")).filter(|_| rest.is_empty());
    }
    secs_of(&format!("{date}T{clock}Z"))
}

/// Seconds since 1970 as the database writes a time: `2026-12-25 10:00:00`.
pub fn sql_of(secs: i64) -> String {
    iso_of(secs)
        .replace('T', " ")
        .trim_end_matches('Z')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stored_shape_reads_as_the_same_second() {
        let t = 1_798_192_800; // 2026-12-25T10:00:00Z
        assert_eq!(secs_of_any("2026-12-25T10:00:00Z"), Some(t));
        assert_eq!(secs_of_any("2026-12-25T10:00:00.000Z"), Some(t));
        assert_eq!(secs_of_any("2026-12-25T10:00:00+00:00"), Some(t));
        assert_eq!(secs_of_any("2026-12-25 10:00:00"), Some(t));
        assert_eq!(secs_of_any("2026-12-25"), Some(t - 36_000));
        assert_eq!(secs_of_any("soon"), None);
        assert_eq!(sql_of(t), "2026-12-25 10:00:00");
    }
}
