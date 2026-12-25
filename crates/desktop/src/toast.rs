//! Windows notifications (Phase 21): a finished download, titles on a list newly available. The toast's XML, built
//! here and escaped, so a title with `&` or `<` in it cannot break or inject into it.

/// The app's AppUserModelID: the one the installer stamps on its Start menu shortcut, which is what lets Windows show
/// a desktop app's notifications and keep its jump list with a pinned shortcut.
pub const APP_ID: &str = "dev.sinephile.app";

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// A toast with a heading and a line.
pub fn xml(heading: &str, line: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape(heading),
        escape(line)
    )
}

/// "Ordet has downloaded", and where it went.
pub fn download_finished(title: &str) -> String {
    xml(
        &format!("{title} has downloaded"),
        "It is in your library, ready to watch.",
    )
}

/// Titles on the person's lists that a source now offers (the daily check, Phase 20).
pub fn newly_available(titles: &[String]) -> Option<String> {
    let line = match titles {
        [] => return None,
        [one] => format!("{one} can be watched now."),
        [one, two] => format!("{one} and {two} can be watched now."),
        [one, rest @ ..] => format!("{one} and {} more can be watched now.", rest.len()),
    };
    Some(xml("From your lists", &line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_escaped() {
        assert_eq!(
            xml("Tom & Jerry <3", "\"quoted\" it's"),
            "<toast><visual><binding template=\"ToastGeneric\"><text>Tom &amp; Jerry &lt;3</text>\
             <text>&quot;quoted&quot; it&apos;s</text></binding></visual></toast>"
        );
        assert!(!xml("a\u{1}b", "").contains('\u{1}'));
    }

    #[test]
    fn the_lists_notice_counts() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(newly_available(&[]), None);
        assert!(newly_available(&t(&["Ordet"]))
            .unwrap()
            .contains("Ordet can be watched now."));
        assert!(newly_available(&t(&["Ordet", "Tabu"]))
            .unwrap()
            .contains("Ordet and Tabu can be watched now."));
        assert!(newly_available(&t(&["Ordet", "Tabu", "Vampyr"]))
            .unwrap()
            .contains("Ordet and 2 more can be watched now."));
        assert!(download_finished("Ordet").contains("Ordet has downloaded"));
    }
}
