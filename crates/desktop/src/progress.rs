//! The taskbar button's one progress bar for every download (Phase 21): how far the downloads in progress are, paused
//! when all of them are, red when one failed, and nothing when none is running.

/// One download, as the bar needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    pub done: u64,
    /// None until the size is known (a magnet's metadata).
    pub total: Option<u64>,
    pub state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Downloading,
    Paused,
    Failed,
    Finished,
}

/// What the taskbar button shows (ITaskbarList3's states).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bar {
    None,
    /// Running, size not known yet.
    Indeterminate,
    Normal(f64),
    Paused(f64),
    Error(f64),
}

fn fraction(items: &[&Item]) -> f64 {
    let total: u64 = items.iter().filter_map(|i| i.total).sum();
    let done: u64 = items
        .iter()
        .filter(|i| i.total.is_some())
        .map(|i| i.done)
        .sum();
    if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64).clamp(0.0, 1.0)
    }
}

/// The bar for `items`: the unfinished ones, by bytes.
pub fn bar(items: &[Item]) -> Bar {
    let open: Vec<&Item> = items
        .iter()
        .filter(|i| i.state != State::Finished)
        .collect();
    if open.is_empty() {
        return Bar::None;
    }
    let f = fraction(&open);
    if open.iter().any(|i| i.state == State::Failed) {
        return Bar::Error(f);
    }
    let running: Vec<&Item> = open
        .iter()
        .copied()
        .filter(|i| i.state == State::Downloading)
        .collect();
    if running.is_empty() {
        return Bar::Paused(f);
    }
    if running.iter().all(|i| i.total.is_none()) {
        return Bar::Indeterminate;
    }
    Bar::Normal(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(done: u64, total: Option<u64>, state: State) -> Item {
        Item { done, total, state }
    }

    #[test]
    fn the_bar_follows_the_downloads() {
        assert_eq!(bar(&[]), Bar::None);
        assert_eq!(bar(&[item(10, Some(10), State::Finished)]), Bar::None);
        assert_eq!(
            bar(&[
                item(1, Some(4), State::Downloading),
                item(3, Some(4), State::Downloading)
            ]),
            Bar::Normal(0.5)
        );
        assert_eq!(
            bar(&[item(0, None, State::Downloading)]),
            Bar::Indeterminate
        );
        assert_eq!(
            bar(&[
                item(0, None, State::Downloading),
                item(1, Some(2), State::Downloading)
            ]),
            Bar::Normal(0.5)
        );
        assert_eq!(bar(&[item(1, Some(4), State::Paused)]), Bar::Paused(0.25));
        assert_eq!(
            bar(&[
                item(1, Some(4), State::Downloading),
                item(0, Some(4), State::Failed)
            ]),
            Bar::Error(0.125)
        );
        assert_eq!(
            bar(&[
                item(4, Some(4), State::Finished),
                item(1, Some(4), State::Downloading)
            ]),
            Bar::Normal(0.25),
            "a finished one no longer counts"
        );
    }
}
