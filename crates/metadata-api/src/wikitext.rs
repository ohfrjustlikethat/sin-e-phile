//! Plain words out of an article's own markup (Phase 26). Wikipedia turns an article into plain text one at a time, but
//! gives the markup of a section of fifty at once: fifty plots an answer, instead of fifty answers.

/// The most articles one [`crate::wikipedia::Wikipedia::plots`] asks about: the API's own limit.
pub const PLOTS_PER_REQUEST: usize = 50;

/// What the section that tells the story is called.
const STORY: &[&str] = &[
    "plot",
    "synopsis",
    "premise",
    "story",
    "summary",
    "overview",
    "storyline",
    "plot summary",
    "plot overview",
    "plot synopsis",
    "plot introduction",
    "story overview",
    "plot and setting",
    "setting and plot",
    "plot and characters",
    "synopsis and characters",
    "synopsis and setting",
    "setting",
    "concept",
    "content",
    "contents",
];

/// Templates that are a word with something said about it: the word is kept. The number is which argument it is.
const WORDS: &[(&str, usize)] = &[
    ("nihongo", 0),
    ("nihongo foot", 0),
    ("nihongo2", 0),
    ("nihongo3", 0),
    ("transliteration", 1),
    ("translit", 1),
    ("transl", 1),
    ("lang", 1),
    ("ill", 0),
    ("interlanguage link", 0),
    ("not a typo", 0),
    ("nowrap", 0),
    ("sic", 0),
    ("abbr", 0),
    ("korean", 0),
];

/// Of brackets within brackets; anything deeper is not prose.
const DEEPEST: usize = 24;

/// The text of a section, if its heading says it tells the story.
pub fn story_section(markup: &str) -> Option<String> {
    let markup = markup.trim_start();
    let (heading, rest) = markup.split_once('\n')?;
    let heading = heading.trim();
    if !heading.starts_with("==") {
        return None;
    }
    let name = plain(heading.trim_matches('=')).trim().to_lowercase();
    if !STORY.contains(&name.as_str()) {
        return None;
    }
    let text = plain(rest);
    (!text.is_empty()).then_some(text)
}

/// Prose without its markup: a paragraph a line.
pub fn plain(markup: &str) -> String {
    let chars: Vec<char> = markup.chars().collect();
    let mut at = 0;
    let mut out = String::with_capacity(markup.len());
    read(&chars, &mut at, &[], 0, &mut out);
    let mut lines: Vec<String> = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        // A heading within the section.
        if line.starts_with("==") && line.ends_with("==") {
            continue;
        }
        let line = line.trim_start_matches(['*', '#', ':', ';']);
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        // What stood in a bracket of its own may be gone.
        lines.push(
            words
                .join(" ")
                .replace("( ", "(")
                .replace(" )", ")")
                .replace(" ()", "")
                .replace(" ,", ",")
                .replace(" .", "."),
        );
    }
    lines.join("\n")
}

fn here(chars: &[char], at: usize, text: &str) -> bool {
    text.chars()
        .enumerate()
        .all(|(i, c)| chars.get(at + i) == Some(&c))
}

/// Read on until one of `ends`, which is stepped over, or the end. Returns which it was.
fn read(
    chars: &[char],
    at: &mut usize,
    ends: &[&str],
    deep: usize,
    out: &mut String,
) -> Option<usize> {
    while *at < chars.len() {
        if let Some(n) = ends.iter().position(|e| here(chars, *at, e)) {
            *at += ends[n].chars().count();
            return Some(n);
        }
        if deep < DEEPEST {
            if here(chars, *at, "<!--") {
                skip_past(chars, at, "-->");
                continue;
            }
            if here(chars, *at, "{|") {
                *at += 2;
                read(chars, at, &["|}"], deep + 1, &mut String::new());
                continue;
            }
            if here(chars, *at, "{{") {
                *at += 2;
                template(chars, at, deep + 1, out);
                continue;
            }
            if here(chars, *at, "[[") {
                *at += 2;
                link(chars, at, deep + 1, out);
                continue;
            }
            if here(chars, *at, "[http") || here(chars, *at, "[//") {
                let mut text = String::new();
                *at += 1;
                read(chars, at, &["]"], deep + 1, &mut text);
                out.push_str(text.split_once(' ').map_or("", |(_, said)| said));
                continue;
            }
            if chars[*at] == '<' && tag(chars, at, out) {
                continue;
            }
        }
        if here(chars, *at, "''") {
            while chars.get(*at) == Some(&'\'') {
                *at += 1;
            }
            continue;
        }
        if chars[*at] == '&' {
            entity(chars, at, out);
            continue;
        }
        if here(chars, *at, "__") {
            let word = chars[*at + 2..]
                .iter()
                .take_while(|c| c.is_ascii_uppercase())
                .count();
            if word > 2 && here(chars, *at + 2 + word, "__") {
                *at += word + 4;
                continue;
            }
        }
        out.push(chars[*at]);
        *at += 1;
    }
    None
}

fn skip_past(chars: &[char], at: &mut usize, end: &str) {
    while *at < chars.len() && !here(chars, *at, end) {
        *at += 1;
    }
    *at = (*at + end.len()).min(chars.len());
}

/// After `{{`: its arguments, and the one that is a word.
fn template(chars: &[char], at: &mut usize, deep: usize, out: &mut String) {
    let mut parts = vec![String::new()];
    loop {
        let last = parts.len() - 1;
        match read(chars, at, &["|", "}}"], deep, &mut parts[last]) {
            Some(0) => parts.push(String::new()),
            _ => break,
        }
    }
    let name = parts[0].trim().replace('_', " ").to_lowercase();
    let mut given = parts[1..]
        .iter()
        .filter(|p| {
            !p.split_once('=')
                .is_some_and(|(k, _)| k.trim().bytes().all(|b| b.is_ascii_alphanumeric()))
        })
        .map(|p| p.trim());
    match name.as_str() {
        "!" => out.push('|'),
        "'" | "'s" => out.push_str(&name),
        "snd" | "spnd" | "spaced ndash" | "endash" | "ndash" => out.push_str(" – "),
        "emdash" | "mdash" | "em dash" => out.push('—'),
        _ => {
            if let Some((_, n)) = WORDS.iter().find(|(w, _)| *w == name) {
                out.push_str(given.nth(*n).unwrap_or(""));
            }
        }
    }
}

/// After `[[`: what a link says, and nothing of a picture.
fn link(chars: &[char], at: &mut usize, deep: usize, out: &mut String) {
    let mut parts = vec![String::new()];
    loop {
        let last = parts.len() - 1;
        match read(chars, at, &["|", "]]"], deep, &mut parts[last]) {
            Some(0) => parts.push(String::new()),
            _ => break,
        }
    }
    let kind = parts[0]
        .split_once(':')
        .map(|(k, _)| k.trim().to_lowercase());
    if matches!(kind.as_deref(), Some("file" | "image" | "category")) {
        return;
    }
    out.push_str(parts.last().map_or("", |p| p.trim_start_matches(':')));
}

/// At `<`: over a tag, and over what is inside one that holds no prose. False when it is only a sign.
fn tag(chars: &[char], at: &mut usize, out: &mut String) -> bool {
    let name: String = chars[*at + 1..]
        .iter()
        .take(12)
        .take_while(|c| c.is_ascii_alphabetic() || **c == '/')
        .collect::<String>()
        .to_lowercase();
    if name.is_empty() {
        return false;
    }
    skip_past(chars, at, ">");
    let alone = *at >= 2 && chars.get(at.saturating_sub(2)) == Some(&'/');
    match name.as_str() {
        "ref" | "gallery" | "table" | "math" | "score" | "timeline" if !alone => {
            let end = format!("</{name}>");
            // Never closed, the rest is its own.
            skip_past(chars, at, &end);
        }
        "br" | "br/" | "p" | "/p" => out.push('\n'),
        _ => {}
    }
    true
}

fn entity(chars: &[char], at: &mut usize, out: &mut String) {
    let name: String = chars[*at + 1..]
        .iter()
        .take(9)
        .take_while(|c| c.is_ascii_alphanumeric() || **c == '#')
        .collect();
    let len = name.chars().count();
    if len == 0 || chars.get(*at + 1 + len) != Some(&';') {
        out.push('&');
        *at += 1;
        return;
    }
    let stands = match name.as_str() {
        "nbsp" | "thinsp" | "ensp" | "emsp" => Some(' '),
        "ndash" => Some('–'),
        "mdash" => Some('—'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "hellip" => Some('…'),
        _ => name
            .strip_prefix("#x")
            .map(|n| u32::from_str_radix(n, 16))
            .or_else(|| name.strip_prefix('#').map(str::parse))
            .and_then(Result::ok)
            .and_then(char::from_u32),
    };
    match stands {
        Some(c) => out.push(c),
        None => {
            out.push('&');
            out.push_str(&name);
            out.push(';');
        }
    }
    *at += len + 2;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plot_is_its_words() {
        let markup = "==Plot==\n{{More plot|date=December 2015}}\n{{Main|List of characters|l1=List of ''X''}}\n\
            Satoshi is a new [[elementary school|primary]] teacher at {{Nihongo|Kamo School|鴨小学校|Kamo Sho}}.<ref \
            name=\"a\">{{cite web|title=A > B|url=http://a.example/}}</ref> His ''class''&nbsp;is wild<ref name=\"a\"/> \
            (see {{lit|x}}).\n===Setting===\n[[File:A.jpg|thumb|A [[lamp]] by night]]\n* A town &amp; its [[lamp]]s, \
            1 < 2.\n{| class=\"wikitable\"\n| {{!}} a || b\n|}\nThe end.<!-- not {{ this -->";
        assert_eq!(
            story_section(markup).as_deref(),
            Some(
                "Satoshi is a new primary teacher at Kamo School. His class is wild (see).\nA town & its lamps, 1 < \
                 2.\nThe end."
            )
        );
    }

    #[test]
    fn only_a_section_that_tells_the_story_is_one() {
        assert_eq!(story_section("==Publication==\nIt ran for years."), None);
        assert_eq!(story_section("No heading at all.\nNone."), None);
        assert_eq!(story_section("==Plot==\n{{No plot|date=May 2020}}\n"), None);
        assert_eq!(
            story_section("== ''Synopsis'' ==\nShe went.").as_deref(),
            Some("She went.")
        );
    }

    #[test]
    fn markup_that_never_ends_ends() {
        for broken in [
            "{{",
            "[[",
            "{|",
            "<ref>",
            "<",
            "&",
            "''",
            "[http",
            "{{a|",
            "[[a|b",
            "<!--",
            "__",
            "&#x;",
            "a {{b [[c",
        ] {
            plain(broken);
        }
        let deep = "[[".repeat(5_000);
        plain(&deep);
        assert_eq!(plain(&"{{a|".repeat(3)), "");
        assert_eq!(
            plain("AT&T & co, &unknown; __x__"),
            "AT&T & co, &unknown; __x__"
        );
    }
}
