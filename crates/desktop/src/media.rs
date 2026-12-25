//! What the media keys' flyout (System Media Transport Controls) shows for what is playing (Phase 21 E2).

use std::path::PathBuf;

/// What is playing, as the window and the catalogue know it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NowPlaying {
    /// The film's title, or the episode's own title.
    pub title: String,
    pub year: Option<i32>,
    /// For an episode: the series' title, and its season and episode numbers.
    pub series: Option<String>,
    pub episode: Option<(u32, u32)>,
    /// A poster on disk, when the catalogue has one.
    pub artwork: Option<PathBuf>,
}

/// The flyout's two lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub title: String,
    pub subtitle: String,
}

/// A film: its title over its year. An episode: the series over "Season 2, episode 5", with the episode's own title
/// after it when it has one that says more than its number.
pub fn display(n: &NowPlaying) -> Display {
    match (&n.series, n.episode) {
        (Some(series), Some((season, episode))) => {
            let mut subtitle = format!("Season {season}, episode {episode}");
            let own = n.title.trim();
            if !own.is_empty()
                && !own.eq_ignore_ascii_case(series)
                && !own.to_ascii_lowercase().starts_with("episode")
            {
                subtitle.push_str(" · ");
                subtitle.push_str(own);
            }
            Display {
                title: series.clone(),
                subtitle,
            }
        }
        _ => Display {
            title: n.title.clone(),
            subtitle: n.year.map(|y| y.to_string()).unwrap_or_default(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_shows_its_title_over_its_year() {
        let n = NowPlaying {
            title: "Ordet".into(),
            year: Some(1955),
            ..Default::default()
        };
        assert_eq!(
            display(&n),
            Display {
                title: "Ordet".into(),
                subtitle: "1955".into()
            }
        );
        let unknown = NowPlaying {
            title: "home video".into(),
            ..Default::default()
        };
        assert_eq!(display(&unknown).subtitle, "");
    }

    #[test]
    fn an_episode_shows_the_series_over_its_numbers_and_its_own_title() {
        let mut n = NowPlaying {
            title: "The Lake".into(),
            series: Some("Twin Peaks".into()),
            episode: Some((2, 5)),
            ..Default::default()
        };
        assert_eq!(
            display(&n),
            Display {
                title: "Twin Peaks".into(),
                subtitle: "Season 2, episode 5 · The Lake".into()
            }
        );
        n.title = "Episode 5".into();
        assert_eq!(display(&n).subtitle, "Season 2, episode 5");
        n.title = "Twin Peaks".into();
        assert_eq!(display(&n).subtitle, "Season 2, episode 5");
    }
}
