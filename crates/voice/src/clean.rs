//! What was heard, as a search (docs/specs/voice-search.md, section 3), and how far it was from what was said.

const COMMANDS: [&str; 6] = [
    "search for",
    "look for",
    "show me",
    "search",
    "find",
    "play",
];

/// The search typed for a heard phrase: spaces collapsed, a trailing `.`, `?` or `!` dropped, a leading command word
/// ("search for", "play", ...) dropped. Titles keep their words and their casing.
pub fn query_from(heard: &str) -> String {
    let mut text = heard.split_whitespace().collect::<Vec<_>>().join(" ");
    while text.ends_with(['.', '?', '!']) {
        text.pop();
    }
    let lower = text.to_lowercase();
    for command in COMMANDS {
        if let Some(rest) = lower.strip_prefix(command) {
            if rest.starts_with(' ') && !rest.trim().is_empty() {
                text = text[command.len()..].trim().to_string();
                break;
            }
        }
    }
    text.trim().to_string()
}

/// A title as words a recogniser can be given (its phrase list, beside dictation): `&` said as "and", everything that
/// is not a letter, a digit or an apostrophe a space. None when nothing sayable is left or it runs past eight words.
pub fn speakable(title: &str) -> Option<String> {
    let mut out = String::with_capacity(title.len());
    for c in title.chars() {
        match c {
            '&' => out.push_str(" and "),
            c if c.is_alphanumeric() || c == '\'' => out.push(c),
            _ => out.push(' '),
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    (!words.is_empty() && words.len() <= 8).then(|| words.join(" "))
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// The word error rate of `heard` against `said`: (substitutions + deletions + insertions) / words said, ignoring case
/// and punctuation. 0 is perfect; it can exceed 1 when much more is heard than was said.
pub fn word_error_rate(said: &str, heard: &str) -> f64 {
    let (r, h) = (words(said), words(heard));
    if r.is_empty() {
        return if h.is_empty() { 0.0 } else { 1.0 };
    }
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    for (i, rw) in r.iter().enumerate() {
        let mut row = vec![i + 1; h.len() + 1];
        for (j, hw) in h.iter().enumerate() {
            let cost = usize::from(rw != hw);
            row[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(row[j] + 1);
        }
        prev = row;
    }
    prev[h.len()] as f64 / r.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heard_phrase_becomes_the_search() {
        assert_eq!(
            query_from("  Search for the   Seventh Seal. "),
            "the Seventh Seal"
        );
        assert_eq!(query_from("play Ordet"), "Ordet");
        assert_eq!(
            query_from("show me films about the sea?"),
            "films about the sea"
        );
        assert_eq!(
            query_from("Findings"),
            "Findings",
            "a word that only starts like a command stays"
        );
        assert_eq!(
            query_from("play"),
            "play",
            "a command with nothing after it stays"
        );
        assert_eq!(
            query_from("Heist films where the plan goes wrong"),
            "Heist films where the plan goes wrong"
        );
    }

    #[test]
    fn titles_become_sayable_phrases() {
        assert_eq!(speakable("Face/Off").as_deref(), Some("Face Off"));
        assert_eq!(
            speakable("Mission: Impossible").as_deref(),
            Some("Mission Impossible")
        );
        assert_eq!(speakable("Tom & Jerry").as_deref(), Some("Tom and Jerry"));
        assert_eq!(
            speakable("Schindler's List").as_deref(),
            Some("Schindler's List")
        );
        assert_eq!(speakable("WALL-E").as_deref(), Some("WALL E"));
        assert_eq!(speakable("8 1/2").as_deref(), Some("8 1 2"));
        assert_eq!(speakable("..."), None);
        assert_eq!(
            speakable("one two three four five six seven eight nine"),
            None
        );
    }

    #[test]
    fn word_error_rate_counts_edits_over_words_said() {
        assert_eq!(
            word_error_rate("the seventh seal", "The Seventh Seal."),
            0.0
        );
        assert!((word_error_rate("the seventh seal", "the seven seal") - 1.0 / 3.0).abs() < 1e-9);
        assert!((word_error_rate("the seventh seal", "seventh seal") - 1.0 / 3.0).abs() < 1e-9);
        assert!((word_error_rate("ordet", "or debt") - 2.0).abs() < 1e-9);
        assert_eq!(word_error_rate("", ""), 0.0);
    }
}
