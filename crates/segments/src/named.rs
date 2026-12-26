//! What a file's own chapter names say. A disc or a careful encoder marks the opening and the credits exactly, so where
//! a chapter is named like one, that wins over any comparison.

use crate::Stretch;

/// A chapter as the file has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub from: f32,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Opening,
    Recap,
    Credits,
}

/// Longer than this and a chapter called "Opening" is the story's.
const LONGEST: f32 = 200.0;

/// The kind a chapter's name gives it, if any. The whole name must say it: "The Opening Night" is a scene.
pub fn kind(title: &str) -> Option<Kind> {
    let title = title.to_lowercase();
    // "02. Opening Credits (0:45)": numbers and marks are not part of the name.
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    match words.join(" ").as_str() {
        "intro" | "introduction" | "opening" | "op" | "ncop" | "opening credits"
        | "opening titles" | "opening theme" | "opening song" | "opening sequence"
        | "main title" | "main titles" | "title sequence" | "titles" | "intro credits"
        | "theme song" | "generique" | "générique" | "vorspann" => Some(Kind::Opening),
        "recap" | "previously" | "previously on" | "last time" | "résumé" => Some(Kind::Recap),
        s if s.starts_with("previously on ") => Some(Kind::Recap),
        "credits" | "end credits" | "ending credits" | "closing credits" | "ending" | "ed"
        | "nced" | "end titles" | "end title" | "outro" | "ending theme" | "ending song"
        | "closing" | "closing titles" | "abspann" | "générique de fin" => Some(Kind::Credits),
        _ => None,
    }
}

/// The parts a file's chapters name, in a film `duration` seconds long. A chapter runs to the next one.
pub fn named(chapters: &[Chapter], duration: f32) -> Vec<(Kind, Stretch)> {
    chapters
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let kind = kind(c.title.as_deref()?)?;
            let at = Stretch {
                from: c.from,
                to: chapters.get(i + 1).map_or(duration, |n| n.from),
            };
            let fits = match kind {
                Kind::Opening | Kind::Recap => at.len() <= LONGEST && at.from < duration / 2.0,
                // "Ending" as the name of a film's last act is long, and starts well before the end.
                Kind::Credits => at.from > duration / 2.0 && at.len() <= duration / 6.0,
            };
            (fits && !at.is_empty()).then_some((kind, at))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapters(all: &[(f32, &str)]) -> Vec<Chapter> {
        all.iter()
            .map(|&(from, title)| Chapter {
                from,
                title: (!title.is_empty()).then(|| title.to_string()),
            })
            .collect()
    }

    #[test]
    fn a_files_own_names_are_read() {
        let file = chapters(&[
            (0.0, "Previously on Harbour"),
            (62.0, "Prologue"),
            (130.0, "Opening Credits"),
            (195.0, "Part A"),
            (700.0, "Part B"),
            (1320.0, "03 - ED"),
            (1410.0, "Preview"),
        ]);
        let at = |from, to| Stretch { from, to };
        assert_eq!(
            named(&file, 1440.0),
            vec![
                (Kind::Recap, at(0.0, 62.0)),
                (Kind::Opening, at(130.0, 195.0)),
                (Kind::Credits, at(1320.0, 1410.0)),
            ]
        );
    }

    #[test]
    fn a_scene_with_the_word_in_its_name_is_a_scene() {
        for title in [
            "The Opening Night",
            "Credits Where Due",
            "Edward",
            "Chapter 1",
            "Extra Credit",
            "An Ending of Sorts",
        ] {
            assert_eq!(kind(title), None, "{title}");
        }
    }

    #[test]
    fn a_long_opening_and_an_early_ending_are_acts_of_the_story() {
        let film = chapters(&[
            (0.0, "Opening"),
            (640.0, "The Heist"),
            (3000.0, "Ending"),
            (6000.0, "Credits"),
        ]);
        assert_eq!(
            named(&film, 6300.0),
            vec![(
                Kind::Credits,
                Stretch {
                    from: 6000.0,
                    to: 6300.0
                }
            )]
        );
    }
}
