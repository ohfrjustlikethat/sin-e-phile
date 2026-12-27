//! What a work is said to be, in the films' own words.

/// Which of Wikidata's genres is which of the films': the same words, so that what is watched can say what to read.
/// Below those, the ones only what is read has.
const GENRES: &[(&str, &[&str])] = &[
    ("Action", &["action", "superhero", "martial art", "battle"]),
    (
        "Adventure",
        &["adventure", "picaresque", "nautical", "pirate", "survival"],
    ),
    ("Biography", &["biograph", "memoir"]),
    (
        "Comedy",
        &[
            "comedy",
            "humor",
            "humour",
            "comic novel",
            "gag",
            "satir",
            "parody",
            "farce",
        ],
    ),
    (
        "Crime",
        &["crime", "noir", "police", "gangster", "detective", "heist"],
    ),
    (
        "Drama",
        &[
            "drama",
            "tragedy",
            "bildungsroman",
            "coming-of-age",
            "saga",
            "social novel",
            "realist",
        ],
    ),
    (
        "Family",
        &["children", "picture book", "fairy tale", "fable"],
    ),
    (
        "Fantasy",
        &[
            "fantasy",
            "isekai",
            "magical girl",
            "fairy tale",
            "supernatural",
            "vampire",
            "magic realis",
            "wuxia",
        ],
    ),
    ("History", &["historical", "history"]),
    ("Horror", &["horror", "zombie", "vampire"]),
    ("Music", &["music"]),
    ("Mystery", &["mystery", "detective", "whodunit"]),
    (
        "Romance",
        &["romance", "romantic", "harem", "love", "yaoi", "yuri"],
    ),
    (
        "Sci-Fi",
        &[
            "science fiction",
            "science fantasy",
            "cyberpunk",
            "steampunk",
            "biopunk",
            "mecha",
            "space opera",
            "dystopia",
            "post-apocalyptic",
            "time-travel",
            "alternate history",
        ],
    ),
    (
        "Sport",
        &[
            "sport",
            "spokon",
            "baseball",
            "football",
            "boxing",
            "basketball",
            "tennis",
            "volleyball",
            "racing",
        ],
    ),
    ("Thriller", &["thriller", "suspense", "spy"]),
    ("War", &["war ", "military"]),
    ("Western", &["western"]),
    ("Boys' love", &["yaoi", "boys' love"]),
    ("Food", &["cooking", "gastronom", "food"]),
    ("Girls' love", &["yuri", "girls' love"]),
    ("Isekai", &["isekai"]),
    ("Mecha", &["mecha"]),
    ("School", &["school"]),
    ("Slice of life", &["slice of life", "iyashikei"]),
    ("Superhero", &["superhero"]),
    ("Supernatural", &["supernatural"]),
];

/// The app's names for what a work is said to be: by Wikidata, or by its own file.
pub fn genres(said: &[String]) -> Vec<String> {
    // "Alternate history" is not history, nor a "love triangle" a genre of its own.
    let said: Vec<String> = said
        .iter()
        .map(|g| {
            let g = g.to_lowercase();
            format!(
                "{} ",
                g.replace("historical fantasy", "historical, fantasy")
            )
        })
        .collect();
    GENRES
        .iter()
        .filter(|(name, words)| {
            said.iter().any(|g| {
                words.iter().any(|w| g.contains(w))
                    && !(*name == "History" && g.contains("alternate"))
            })
        })
        .map(|(name, _)| (*name).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(said: &[&str]) -> Vec<String> {
        genres(&said.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn genres_are_the_films_own_where_there_is_one() {
        assert_eq!(
            all(&["mystery anime and manga", "detective fiction"]),
            ["Crime", "Mystery"]
        );
        assert_eq!(all(&["isekai"]), ["Fantasy", "Isekai"]);
        assert_eq!(all(&["alternate history comics"]), ["Sci-Fi"]);
        assert_eq!(all(&["historical fantasy"]), ["Fantasy", "History"]);
        assert_eq!(all(&["war novel"]), ["War"]);
        assert_eq!(
            all(&["epistolary novel", "fiction", "roman à clef"]),
            [""; 0]
        );
        assert_eq!(all(&["spokon"]), ["Sport"]);
    }
}
