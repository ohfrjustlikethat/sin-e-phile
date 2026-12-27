//! What a book is about, out of how an encyclopedia opens on it (Phase 26).
//!
//! An article on a manga begins with who drew it, which magazine it ran in, how many volumes it filled, who licensed it
//! and what was made of it. Between those there is often one sentence of what happens. Embedded whole, every manga is
//! near every other for having run in a magazine; shown whole, it answers none of what somebody choosing a book asks.

/// Sentences saying any of these are about the book's making and selling, not about what is in it.
const TRADE: &[&str] = &[
    "serializ",
    "serialis",
    "tankōbon",
    "publish",
    "publication",
    "licens",
    "localiz",
    "localis",
    "adaptation",
    "adapted",
    "aired",
    "premiere",
    "released",
    "imprint",
    "magazine",
    "newspaper",
    "syndicat",
    "copies",
    "bestsell",
    "best-sell",
    "best sell",
    "award",
    "prize",
    "nominat",
    "sequel",
    "prequel",
    "spin-off",
    "spinoff",
    "translat",
    "circulation",
    "critic",
    "reception",
    "praise",
    "acclaim",
    "reviews",
    "edition",
    "issues",
    "volumes",
    "written by",
    "illustrated by",
    "written and",
    "created by",
    "drawn by",
    "artwork",
    "franchise",
    "episode",
    "anime",
    "film",
    "television",
    "video game",
    "website",
    "trilogy",
    "in the series",
    "of the series",
    "wrote the",
    "dedicated",
    "debut",
    "screenplay",
    "theatrical",
    "copyright",
    "announced",
    "credited",
    "anthology",
    "collected",
    "collection",
    "cancelled",
    "hiatus",
    "also known as",
    "ran in",
    "ran from",
    "appeared in",
    "continuation",
    "publisher",
    "free software",
    "merger",
    "considered",
    "regarded",
    "ranked",
];

/// Words that end with a point and end no sentence.
const SHORTENED: &[&str] = &[
    "lit", "mr", "mrs", "ms", "dr", "st", "vs", "no", "vol", "jr", "sr", "prof", "col", "gen",
    "lt", "capt", "sgt", "etc", "e.g", "i.e", "u.s", "approx", "ca", "c", "ch", "op",
];

/// The kinds of thing an article says its subject is.
const THINGS: &[&str] = &[
    "novel",
    "novella",
    "manga",
    "manhwa",
    "manhua",
    "webtoon",
    "webcomic",
    "comic",
    "comics",
    "strip",
    "series",
    "book",
    "story",
    "play",
    "poem",
    "memoir",
    "autobiography",
    "biography",
    "tale",
    "fable",
    "satire",
    "album",
    "yonkoma",
    "novelette",
    "trilogy",
];

/// Words that say nothing of what a story is like.
const PLAIN: &[&str] = &[
    "mini-series",
    "miniseries",
    "issue",
    "and",
    "completed",
    "discontinued",
    "controversial",
    "long-running",
    "best-selling",
    "bestselling",
    "language",
    "crossover",
    "adult",
    "light",
    "short",
    "graphic",
    "web",
    "book",
    "monthly",
    "weekly",
    "daily",
    "limited",
    "ongoing",
    "one-shot",
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "final",
    "debut",
    "original",
    "syndicated",
    "self-published",
    "standalone",
    "stand-alone",
    "popular",
    "famous",
    "best-known",
    "collected",
    "digital",
    "online",
    "independent",
    "published",
    "book-length",
    "full-length",
    "single",
    "four-panel",
    "newspaper",
    "unfinished",
    "english-language",
    "photo-based",
    "serialized",
    "new",
];

/// Where a definition stops saying what its subject is.
const THEN: &[&str] = &[
    " by ",
    " written",
    " created",
    " published",
    " illustrated",
    " drawn",
    " authored",
    " which",
    " that",
    " about",
    " in which",
    " set ",
    " originally",
    " first ",
    " from ",
    " based ",
    " featuring",
    " following",
    " released",
    " serialized",
    " serialised",
    ", ",
    " (",
    " and written",
    " and illustrated",
    " in ",
];

/// Where a definition begins to say what happens.
const ABOUT: &[&str] = &[
    " about ",
    " that follows ",
    " which follows ",
    " following ",
    " in which ",
    " set in ",
    " set on ",
    " that tells ",
    " which tells ",
    " centered on ",
    " centred on ",
    " revolving around ",
    " focusing on ",
    " depicting ",
    " telling ",
];

/// What the opening of an article says of its subject.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Story {
    /// What it is, when that is more than its form: "post-apocalyptic zombie novel".
    pub is: Option<String>,
    /// What happens in it, or what it is about.
    pub text: String,
}

impl Story {
    /// All of it as prose: "A post-apocalyptic zombie novel. As the story opens, …"
    pub fn told(&self) -> String {
        let is = self.is.as_deref().map(|is| {
            let vowel = is.starts_with(['a', 'e', 'i', 'o', 'A', 'E', 'I', 'O']);
            format!("{} {is}.", if vowel { "An" } else { "A" })
        });
        let text = Some(self.text.trim())
            .filter(|t| !t.is_empty())
            .map(str::to_owned);
        let said: Vec<String> = is.into_iter().chain(text).collect();
        said.join(" ")
    }
}

/// Words a sentence begins with when it goes on from one before it.
const GOING_ON: &[&str] = &[
    "however",
    "which",
    "but",
    "and",
    "also",
    "additionally",
    "furthermore",
    "moreover",
    "nevertheless",
    "nonetheless",
    "subsequently",
    "therefore",
    "thus",
    "instead",
    "similarly",
];

/// What was before it is not there, so it would not be understood: "However, he took this back", or "Studios."
fn goes_on(sentence: &str) -> bool {
    let first = sentence.split([' ', ',']).next().unwrap_or("");
    sentence.split_whitespace().nth(2).is_none()
        || GOING_ON.contains(&first.to_lowercase().as_str())
}

/// The beginning of a text in whole sentences, at most `most` characters; its first cut short if even that is longer.
/// A sentence that goes on from one that was left out is no beginning, unless there is no other.
pub fn beginning(text: &str, most: usize) -> String {
    let mut kept = String::new();
    let all = sentences(text);
    let first = all.iter().position(|s| !goes_on(s)).unwrap_or(0);
    for sentence in all.into_iter().skip(first) {
        let long = kept.chars().count() + sentence.chars().count() + 1;
        if long > most {
            break;
        }
        if !kept.is_empty() {
            kept.push(' ');
        }
        kept.push_str(sentence);
    }
    if kept.is_empty() {
        let cut: String = text.chars().take(most).collect();
        let whole = cut
            .rsplit_once(' ')
            .map_or(cut.as_str(), |(whole, _)| whole);
        if !whole.is_empty() {
            kept = format!("{}…", whole.trim_end_matches([',', ';', ':']));
        }
    }
    kept
}

/// Read the opening of an article on a book, comic or manga.
pub fn story(opening: &str) -> Story {
    let plain = without_other_scripts(opening);
    let mut found = Story::default();
    let mut kept: Vec<String> = Vec::new();
    for (n, sentence) in sentences(&plain).into_iter().enumerate() {
        let lower = sentence.to_lowercase();
        if let Some(definition) = (n < 2 && found.is.is_none())
            .then(|| definition(sentence))
            .flatten()
        {
            found.is = Some(definition);
            if let Some(about) = tail(sentence) {
                kept.push(about);
            }
            continue;
        }
        if n == 0 {
            // Whatever the first sentence is, it introduces the thing by its name.
            kept.extend(tail(sentence));
            continue;
        }
        if TRADE.iter().any(|t| lower.contains(t)) {
            continue;
        }
        kept.push(sentence.to_owned());
    }
    found.is = found.is.filter(|is| says_something(is));
    found.text = kept.join(" ");
    found
}

/// "post-apocalyptic zombie novel", of "X is a 2009 post-apocalyptic zombie novel by first-time author Y".
fn definition(sentence: &str) -> Option<String> {
    let at = [" is a ", " is an ", " was a ", " was an ", " is the "]
        .iter()
        .filter_map(|v| sentence.find(v).map(|at| at + v.len()))
        .min()?;
    let rest = &sentence[at..];
    let end = THEN
        .iter()
        .filter_map(|t| rest.find(t))
        .min()
        .unwrap_or(rest.trim_end_matches('.').len());
    let mut words: Vec<&str> = rest[..end]
        .trim()
        .trim_end_matches('.')
        .split(' ')
        .filter(|w| !w.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        .collect();
    let last = words.last()?.rsplit('-').next()?.to_lowercase();
    if !THINGS.contains(&last.as_str()) || words.len() > 10 {
        return None;
    }
    // "Title character of a strip", "sister title to a series".
    if words.iter().any(|w| ["of", "to", "adapted"].contains(w)) {
        return None;
    }
    while words.first().is_some_and(|w| is_plain(w)) {
        words.remove(0);
    }
    Some(words.join(" "))
}

/// A word that says nothing of what a story is like: how many parts it has, or how often they came.
fn is_plain(word: &str) -> bool {
    let word = word.to_lowercase();
    let word = word.trim_end_matches(',');
    PLAIN.contains(&word)
        || THINGS.contains(&word)
        || ["-volume", "-issue", "-part", "-weekly", "-lived", "0s"]
            .iter()
            .any(|e| word.ends_with(e))
}

/// More than a nationality and a form.
fn says_something(is: &str) -> bool {
    is.split(' ')
        .any(|w| w.chars().next().is_some_and(char::is_lowercase) && !is_plain(w))
}

/// What a definition goes on to say happens: "About a wild wolf dog's journey to domestication."
fn tail(sentence: &str) -> Option<String> {
    let at = ABOUT.iter().filter_map(|a| sentence.find(a)).min()? + 1;
    let said = sentence[at..].trim();
    if said.split(' ').count() < 4 || TRADE.iter().any(|t| said.to_lowercase().contains(t)) {
        return None;
    }
    let mut chars = said.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// Its sentences, whole.
fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut from = 0;
    let bytes = text.as_bytes();
    for (at, c) in text.char_indices() {
        let ends = match c {
            '\n' => true,
            '.' | '!' | '?' | '"' | '”' => {
                let next = at + c.len_utf8();
                let closes = matches!(c, '"' | '”');
                if closes && !(at > 0 && matches!(bytes[at - 1], b'.' | b'!' | b'?')) {
                    false
                } else {
                    let mut after = text[next..].chars();
                    let spaced = after.next().is_some_and(char::is_whitespace);
                    let begins = after
                        .find(|c| !c.is_whitespace())
                        .is_none_or(|c| !c.is_lowercase());
                    spaced && begins && (c != '.' || !shortened(&text[from..at]))
                }
            }
            _ => false,
        };
        if ends {
            let end = at + if c == '\n' { 0 } else { c.len_utf8() };
            let sentence = text[from..end].trim();
            if !sentence.is_empty() {
                found.push(sentence);
            }
            from = at + c.len_utf8();
        }
    }
    let last = text[from..].trim();
    if !last.is_empty() {
        found.push(last);
    }
    found
}

/// The word before a point is an initial, or a word cut short.
fn shortened(before: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let lone = word.chars().filter(|c| c.is_alphabetic()).count() == 1
        && word.chars().all(|c| c.is_uppercase() || c == '.');
    lone || SHORTENED.contains(&word.to_lowercase().as_str())
}

/// Without the brackets that give a name in another script, or say how it is spelt or read.
fn without_other_scripts(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut held = String::new();
    let mut deep = 0usize;
    for c in text.chars() {
        match c {
            '(' => {
                deep += 1;
                held.push(c);
            }
            ')' if deep > 0 => {
                deep -= 1;
                held.push(c);
                if deep == 0 {
                    if !of_a_name(&held) {
                        out.push_str(&held);
                    } else if out.ends_with(' ') {
                        out.pop();
                    }
                    held.clear();
                }
            }
            _ if deep > 0 => held.push(c),
            _ => out.push(c),
        }
    }
    out.push_str(&held);
    out
}

fn of_a_name(brackets: &str) -> bool {
    let lower = brackets.to_lowercase();
    brackets.chars().any(|c| c as u32 > 0x2FF && c.is_alphabetic())
        || ["lit.", "japanese", "korean", "french:", "stylized", "stylised", "swedish:", "german:", "abbreviat"]
            .iter()
            .any(|w| lower.contains(w))
        // Years of a life or of a run.
        || brackets.chars().all(|c| c.is_ascii_digit() || "()–- ,present".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_story_is_told_between_the_facts_of_its_publishing() {
        let found = story(
            "Harbour Lights (Japanese: 港の灯, Hepburn: Minato no Akari; lit. 'Lights of the Harbour') is a Japanese \
             manga series written and illustrated by A. B. Writer. It was serialized in a shōnen manga magazine from \
             September 1991 to 1999 and collected into 42 tankōbon volumes. The story follows Dr. Hana, a keeper of \
             the last lamp on a drowned coast. She trusts nobody.\nIt was followed by five sequels.",
        );
        assert_eq!(found.is, None);
        assert_eq!(
            found.text,
            "The story follows Dr. Hana, a keeper of the last lamp on a drowned coast. She trusts nobody."
        );
    }

    #[test]
    fn a_definition_says_what_kind_it_is_and_what_it_is_about() {
        let found = story(
            "The Lamp is a 1954 epic gothic novel by American author A. Novelist (1876–1916) about a keeper's journey \
             home across the ice. First serialized in a magazine, it was published in book form in 1955.",
        );
        assert_eq!(found.is.as_deref(), Some("epic gothic novel"));
        assert_eq!(found.text, "About a keeper's journey home across the ice.");
    }

    #[test]
    fn nothing_but_trade_is_no_story() {
        let found = story(
            "The Lamp is a Japanese light novel series written by A. Writer. It is licensed in North America. An anime \
             television series adaptation aired from July to September 2017.",
        );
        assert_eq!(found, Story::default());
        assert_eq!(story(""), Story::default());
        assert_eq!(story("(((").text, "");
        assert_eq!(story("").told(), "");
    }

    #[test]
    fn a_story_is_told_with_what_it_is_and_cut_at_a_sentence() {
        let both = Story {
            is: Some("epic gothic novel".into()),
            text: "A keeper goes home. She trusts nobody.".into(),
        };
        assert_eq!(
            both.told(),
            "An epic gothic novel. A keeper goes home. She trusts nobody."
        );
        assert_eq!(beginning(&both.text, 25), "A keeper goes home.");
        assert_eq!(beginning(&both.text, 99), both.text);
        assert_eq!(beginning("One long, unending sentence", 12), "One long…");
        assert_eq!(beginning("", 12), "");
        let after =
            "However, he took this back. Studios. A lamp is lit on the hill. However, it goes out.";
        assert_eq!(
            beginning(after, 99),
            "A lamp is lit on the hill. However, it goes out."
        );
        assert_eq!(beginning("But she stayed.", 99), "But she stayed.");
        let second = story("The Lamp is the second novel by A. Writer. It is set on a cold coast.");
        assert_eq!(
            (second.is, second.text.as_str()),
            (None, "It is set on a cold coast.")
        );
    }

    #[test]
    fn sentences_end_where_they_end() {
        let text =
            "By J. K. Someone of the U.S. army. He said \"Go.\" She went! No. 9 left. 1990 came.";
        assert_eq!(
            sentences(text),
            [
                "By J. K. Someone of the U.S. army.",
                "He said \"Go.\"",
                "She went!",
                "No. 9 left.",
                "1990 came."
            ]
        );
    }
}
