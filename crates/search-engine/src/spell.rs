//! Appendix F, I36: typo tolerance by spelling correction (D30, D31).
//!
//! The trigram tier answered a misspelling by OR-ing every three-letter window of it over 2.7 million titles (p95
//! 690 ms on the typo set, over a second at worst), and in hybrid search it hardly ever ran: the meaning half filled the
//! page first, so "Seven Samuri" found Baahubali.
//!
//! Now, when the exact-title tier finds nothing, the query's words are checked against the search index's own
//! vocabulary (titles, other names, people, folded as the index folds them). A word nobody uses, or one used a handful
//! of times beside a word ten times commoner an edit away, is offered its nearest common words: within one edit for a
//! short word, two for a longer one (a letter dropped, added, changed, or two neighbours swapped). Two known words that
//! make a common word together ("fire flies") are offered joined. Each combination is put to the exact-title tier, best
//! first: the tier is the judge, so a wrong guess finds nothing and changes nothing.

/// Words of at most this many letters are corrected by one edit; longer ones by up to two.
pub const ONE_EDIT_UP_TO: usize = 5;
/// Shorter words are never corrected: too many neighbours one edit away.
pub const SHORTEST: usize = 4;
/// Longer words are left alone (and the distance works in a fixed buffer).
pub const LONGEST: usize = 24;
/// The fewest titles or names a word must be in to be a correction.
pub const COMMON: u32 = 20;
/// A word the index knows is corrected only if this rare ("samuri" is in 2, "kurosowa" in 4) ...
pub const RARE_UP_TO: u32 = 5;
/// ... and only to a word this many times commoner;
pub const RARER_BY: u32 = 10;
/// or if at most this rare ("deth" is in 16: names, a band) ...
pub const UNCOMMON_UP_TO: u32 = 50;
/// ... to a word this many times commoner ("death", in 9,013). "mision" (353, Spanish) beside "mission" (2,243) and
/// "grief" (449) beside "brief" (491) are left alone.
pub const FAR_RARER_BY: u32 = 100;
/// A join must be in at least this many titles or names ("fullmetal" is in 17).
pub const JOIN_AT_LEAST: u32 = 5;
/// Each part of a join this long at least: two real words, not a contraction's pieces ("aren" and "t").
pub const JOIN_PARTS_AT_LEAST: usize = 3;
/// The nearest words offered for each misspelling.
pub const OFFERED: usize = 3;
/// The most combinations put to the exact-title tier for one query.
pub const TRIES: usize = 8;

/// The words a misspelling can become: plain ASCII words of three letters or more in at least [`COMMON`] titles or
/// names, grouped by length (about 125,000 over the whole catalogue, 1.4 MB).
#[derive(Debug, Default)]
pub struct Vocabulary {
    /// Indexed by length: that length's words end to end, and how many titles use each.
    groups: Vec<Group>,
    words: usize,
}

#[derive(Debug, Default)]
struct Group {
    text: Vec<u8>,
    docs: Vec<u32>,
}

impl Vocabulary {
    pub fn new(words: impl IntoIterator<Item = (String, u32)>) -> Self {
        let mut groups: Vec<Group> = (0..=LONGEST).map(|_| Group::default()).collect();
        let mut count = 0;
        for (word, docs) in words {
            if docs < COMMON || !plain(&word) || word.len() < 3 || word.len() > LONGEST {
                continue;
            }
            let g = &mut groups[word.len()];
            g.text.extend_from_slice(word.as_bytes());
            g.docs.push(docs);
            count += 1;
        }
        Vocabulary {
            groups,
            words: count,
        }
    }

    pub fn len(&self) -> usize {
        self.words
    }

    pub fn is_empty(&self) -> bool {
        self.words == 0
    }

    /// The nearest common words to `word`, at most [`OFFERED`], nearest first and commoner first among equals.
    pub fn nearest(&self, word: &str) -> Vec<&str> {
        let len = word.len();
        let reach = if len <= ONE_EDIT_UP_TO { 1 } else { 2 };
        let mut found: Vec<(usize, u32, &str)> = Vec::new();
        for l in len.saturating_sub(reach)..=(len + reach).min(LONGEST) {
            let Some(g) = self.groups.get(l) else {
                continue;
            };
            if l == 0 {
                continue;
            }
            for (i, candidate) in g.text.chunks_exact(l).enumerate() {
                if candidate == word.as_bytes() {
                    continue;
                }
                if let Some(d) = distance(word.as_bytes(), candidate, reach) {
                    // Plain ASCII on the way in (`new`), so always valid.
                    let text = std::str::from_utf8(candidate).unwrap_or_default();
                    found.push((d, g.docs[i], text));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
        found.into_iter().take(OFFERED).map(|(_, _, w)| w).collect()
    }

    /// The respellings of a query to put to the exact-title tier, best first, at most [`TRIES`], never the query as
    /// typed. `words` are the query's ([`words`]) with how many titles use each; `joins[i]` how many use `words[i]`
    /// and `words[i + 1]` written as one.
    pub fn variants(&self, words: &[(String, u32)], joins: &[u32]) -> Vec<String> {
        // Each word's choices: itself, or for a misspelling its nearest common words (and itself last, if the index
        // knows it at all: a rare word may be meant).
        let choices: Vec<Vec<&str>> = words
            .iter()
            .map(|(word, docs)| {
                let mut options = Vec::new();
                if worth_checking(word) && *docs <= UNCOMMON_UP_TO {
                    let floor = correction_floor(*docs);
                    options = self
                        .nearest(word)
                        .into_iter()
                        .filter(|c| self.docs(c).unwrap_or(0) >= floor)
                        .collect();
                }
                if options.is_empty() || *docs > 0 {
                    options.push(word.as_str());
                }
                options
            })
            .collect();

        let mut out: Vec<String> = Vec::new();
        let push = |v: String, out: &mut Vec<String>| {
            if !out.contains(&v) {
                out.push(v);
            }
        };
        // Every combination, fewest and nearest changes first: the sum of each word's choice.
        let mut combos: Vec<Vec<usize>> = vec![vec![]];
        for c in &choices {
            combos = combos
                .into_iter()
                .flat_map(|prefix| {
                    (0..c.len()).map(move |i| {
                        let mut p = prefix.clone();
                        p.push(i);
                        p
                    })
                })
                .take(256)
                .collect();
        }
        combos.sort_by_key(|p| p.iter().sum::<usize>());
        let typed: Vec<&str> = words.iter().map(|(w, _)| w.as_str()).collect();
        let best: Vec<&str> = choices.iter().map(|c| c[0]).collect();
        for p in combos {
            let respelt: Vec<&str> = p.iter().zip(&choices).map(|(&i, c)| c[i]).collect();
            if respelt != typed {
                push(respelt.join(" "), &mut out);
            }
        }
        // Two known words that are one common word: "fire flies", "dr strange love", "full metal".
        for (i, &docs) in joins.iter().enumerate() {
            if docs < JOIN_AT_LEAST || i + 1 >= words.len() {
                continue;
            }
            let one = format!("{}{}", typed[i], typed[i + 1]);
            for base in [&best, &typed] {
                let mut joined: Vec<&str> = base.to_vec();
                joined.splice(i..=i + 1, [one.as_str()]);
                push(joined.join(" "), &mut out);
            }
        }
        // Joins are few and exact; put them before the further guesses.
        out.sort_by_key(|v| v.split(' ').count() == words.len());
        out.truncate(TRIES);
        out
    }

    /// How many titles use a word that is in the vocabulary.
    fn docs(&self, word: &str) -> Option<u32> {
        let g = self.groups.get(word.len())?;
        if word.is_empty() {
            return None;
        }
        g.text
            .chunks_exact(word.len())
            .position(|c| c == word.as_bytes())
            .map(|i| g.docs[i])
    }
}

/// How many titles a correction of a word used by `docs` must be in.
pub fn correction_floor(docs: u32) -> u32 {
    let by = if docs <= RARE_UP_TO {
        RARER_BY
    } else {
        FAR_RARER_BY
    };
    docs.saturating_mul(by).max(COMMON)
}

/// Whether a word could be a misspelling worth looking up: plain letters, [`SHORTEST`] to [`LONGEST`] of them.
pub fn worth_checking(word: &str) -> bool {
    (SHORTEST..=LONGEST).contains(&word.len()) && plain(word)
}

fn plain(word: &str) -> bool {
    word.bytes().all(|b| b.is_ascii_lowercase())
}

/// The words of a query as the index's tokenizer sees them: lower case, accents folded for the common Latin letters,
/// split on anything not a letter or digit.
pub fn words(query: &str) -> Vec<String> {
    let folded: String = query
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
            'è' | 'é' | 'ê' | 'ë' | 'ē' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' => 'o',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect();
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The optimal-string-alignment distance between two words (Damerau: two neighbours swapped is one edit), if at most
/// `max`; `None` past it, or for a word longer than [`LONGEST`]. No allocation: three rows on the stack.
pub fn distance(a: &[u8], b: &[u8], max: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max || a.len() > LONGEST || b.len() > LONGEST {
        return None;
    }
    let mut before = [0usize; LONGEST + 1];
    let mut previous = [0usize; LONGEST + 1];
    let mut row = [0usize; LONGEST + 1];
    for (j, cell) in previous.iter_mut().enumerate().take(b.len() + 1) {
        *cell = j;
    }
    for i in 1..=a.len() {
        row[0] = i;
        let mut least = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut d = (previous[j] + 1)
                .min(row[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(before[j - 2] + 1);
            }
            row[j] = d;
            least = least.min(d);
        }
        if least > max {
            return None;
        }
        before = previous;
        previous = row;
    }
    let d = previous[b.len()];
    (d <= max).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vocabulary() -> Vocabulary {
        Vocabulary::new(
            [
                ("seven", 900),
                ("samurai", 782),
                ("samuri", 2),
                ("samuel", 700),
                ("cowboy", 400),
                ("bebop", 43),
                ("spirited", 70),
                ("away", 2000),
                ("kurosawa", 428),
                ("fireflies", 122),
                ("firefly", 300),
                ("grave", 300),
                ("fire", 3000),
                ("flies", 900),
                ("solaris", 37),
                ("films", 1379),
                ("about", 5505),
                ("grief", 449),
                ("brief", 4491),
                ("death", 9013),
                ("deth", 16),
                ("mision", 353),
                ("mission", 2243),
                ("note", 800),
                ("dead", 9000),
            ]
            .map(|(w, d)| (w.to_string(), d)),
        )
    }

    fn counted(v: &Vocabulary, query: &str, known: &[(&str, u32)]) -> Vec<(String, u32)> {
        words(query)
            .into_iter()
            .map(|w| {
                let docs = known
                    .iter()
                    .find(|(k, _)| *k == w)
                    .map(|(_, d)| *d)
                    .or_else(|| v.docs(&w))
                    .unwrap_or(0);
                (w, docs)
            })
            .collect()
    }

    #[test]
    fn the_distance_counts_a_swap_as_one() {
        let d = |a: &str, b: &str, m| distance(a.as_bytes(), b.as_bytes(), m);
        assert_eq!(d("bebob", "bebop", 1), Some(1));
        assert_eq!(
            d("spirtied", "spirited", 2),
            Some(1),
            "two neighbours swapped"
        );
        assert_eq!(d("awya", "away", 1), Some(1));
        assert_eq!(d("fireflys", "fireflies", 2), Some(2));
        assert_eq!(d("samuri", "samurai", 1), Some(1));
        assert_eq!(d("abcd", "wxyz", 2), None);
        assert_eq!(d("same", "same", 0), Some(0));
        assert_eq!(d("ab", "abcd", 1), None, "lengths too far apart");
    }

    #[test]
    fn the_nearest_words_come_nearest_first_then_commonest() {
        let v = vocabulary();
        assert_eq!(v.nearest("samuri"), vec!["samurai", "samuel"]);
        assert_eq!(
            v.nearest("fireflys"),
            vec!["firefly", "fireflies"],
            "both offered: the tier decides"
        );
        assert_eq!(v.nearest("deth"), vec!["death"], "dead is two changes away");
    }

    #[test]
    fn a_misspelling_is_respelt_with_its_nearest_common_words() {
        let v = vocabulary();
        let tries = |q: &str| {
            v.variants(
                &counted(&v, q, &[]),
                &vec![0; words(q).len().saturating_sub(1)],
            )
        };
        assert_eq!(
            tries("Seven Samuri")[0],
            "seven samurai",
            "rare, beside a word ten times commoner"
        );
        assert_eq!(tries("Cowboy Bebob")[0], "cowboy bebop");
        assert_eq!(tries("Spirtied Away")[0], "spirited away");
        assert_eq!(tries("Deth Note")[0], "death note");
        assert!(tries("Grave of the Fireflys").contains(&"grave of the fireflies".to_string()));
    }

    #[test]
    fn known_words_and_short_ones_are_left_alone() {
        let v = vocabulary();
        let tries = |q: &str| v.variants(&counted(&v, q, &[("of", 9000), ("the", 9000)]), &[0; 4]);
        assert!(
            tries("films about grief").is_empty(),
            "every meaning query: grief stays grief"
        );
        assert!(
            tries("mision").is_empty(),
            "a word in 353 titles beside one in 2,243"
        );
        assert!(tries("Solaris").is_empty());
        assert!(tries("Up").is_empty(), "too short to correct");
        assert!(tries("2001").is_empty(), "no word worth a guess");
    }

    #[test]
    fn two_known_words_that_are_one_common_word_are_joined() {
        let v = vocabulary();
        let q = counted(
            &v,
            "Grave of the Fire Flies",
            &[("of", 9000), ("the", 9000)],
        );
        let tries = v.variants(&q, &[0, 0, 0, 122]);
        assert_eq!(tries, vec!["grave of the fireflies"]);
    }

    #[test]
    fn the_tries_are_capped() {
        let v = vocabulary();
        let q = counted(&v, "samuri samuri samuri samuri", &[]);
        assert!(v.variants(&q, &[0, 0, 0]).len() <= TRIES);
    }

    #[test]
    fn the_words_are_split_and_folded_as_the_index_does() {
        assert_eq!(words("Amélie: L'Été!"), vec!["amelie", "l", "ete"]);
    }
}
