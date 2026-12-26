//! What a person wants when an opening, a recap or the credits come: to be asked, to have it skipped, or to be left
//! alone. They can say so; until they do it is learnt from what they did with the button.

use sinephile_persistence::repositories::SkipHabit;

/// Offers let pass in a row before the asking stops: they like this part, or do not want a button over it.
pub const PASSED_ENOUGH: i64 = 6;
/// Offers taken in a row before the player offers to do it by itself.
pub const TAKEN_ENOUGH: i64 = 5;

/// What happens when the part comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// A button. `always` when they have taken it so often that the button also offers to stop asking.
    Ask { always: bool },
    /// Skipped, and said so.
    ByItself,
    /// Nothing.
    Never,
}

pub fn skip(habit: &SkipHabit) -> Skip {
    match habit.chosen.as_deref() {
        Some("always") => Skip::ByItself,
        Some("never") => Skip::Never,
        // Chosen: asked every time, whatever they do with it, and not asked about the asking.
        Some(_) => Skip::Ask { always: false },
        None if habit.passed >= PASSED_ENOUGH => Skip::Never,
        None => Skip::Ask {
            always: habit.taken >= TAKEN_ENOUGH,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn habit(passed: i64, taken: i64, chosen: Option<&str>) -> SkipHabit {
        SkipHabit {
            passed,
            taken,
            chosen: chosen.map(Into::into),
        }
    }

    #[test]
    fn someone_who_never_skips_stops_being_asked() {
        assert_eq!(skip(&habit(0, 0, None)), Skip::Ask { always: false });
        assert_eq!(
            skip(&habit(PASSED_ENOUGH - 1, 0, None)),
            Skip::Ask { always: false }
        );
        assert_eq!(skip(&habit(PASSED_ENOUGH, 0, None)), Skip::Never);
    }

    #[test]
    fn someone_who_always_skips_is_offered_to_have_it_done() {
        assert_eq!(
            skip(&habit(0, TAKEN_ENOUGH - 1, None)),
            Skip::Ask { always: false }
        );
        assert_eq!(
            skip(&habit(0, TAKEN_ENOUGH, None)),
            Skip::Ask { always: true }
        );
    }

    #[test]
    fn what_they_chose_outweighs_what_they_did() {
        assert_eq!(skip(&habit(0, 0, Some("always"))), Skip::ByItself);
        assert_eq!(skip(&habit(0, 40, Some("never"))), Skip::Never);
        assert_eq!(
            skip(&habit(40, 0, Some("ask"))),
            Skip::Ask { always: false }
        );
    }
}
