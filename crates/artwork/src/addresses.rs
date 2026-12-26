//! Appendix F, I82: how long TMDB's answer about a title's picture is kept before it is asked again. An address is
//! kept for a month (TMDB rarely changes a title's chosen poster, and the image itself is cached by address); "TMDB has
//! none" for a week, because a picture may be added.

/// Days an address is kept.
pub const ADDRESS_DAYS: i64 = 30;
/// Days "none" is kept.
pub const NONE_DAYS: i64 = 7;

/// Whether what was learnt at `fetched` (seconds since 1970) still stands at `now`: an address for a month, "none" for a
/// week. A time in the future (a clock set back) does not stand.
pub fn still_good(has_address: bool, fetched: i64, now: i64) -> bool {
    let days = if has_address { ADDRESS_DAYS } else { NONE_DAYS };
    now >= fetched && now - fetched < days * 86_400
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_keeps_a_month_and_none_a_week() {
        let day = 86_400;
        assert!(still_good(true, 0, 29 * day));
        assert!(!still_good(true, 0, 30 * day));
        assert!(still_good(false, 0, 6 * day));
        assert!(
            !still_good(false, 0, 7 * day),
            "a picture may have been added since"
        );
        assert!(!still_good(true, 10 * day, 0), "a clock set back");
    }
}
