//! Channel up, channel down, and a number typed: which channel of a list each of them means.

use std::collections::HashSet;

/// The channel `step` places from `id` in `all`, over those in `alive` and round the ends. The one being stood on is
/// often a dead one, which is when somebody presses this; it keeps its place in the list though it is not gone to
/// again. One the list does not have at all (it was found another way) gives the first.
pub fn beside(all: &[i64], alive: &[i64], id: i64, step: i64) -> Option<i64> {
    // With every channel dead there is nothing to pass over them for.
    let alive = if alive.is_empty() { all } else { alive };
    let first = *alive.first()?;
    let Some(at) = all.iter().position(|c| *c == id) else {
        return Some(first);
    };
    let there: HashSet<i64> = alive.iter().copied().collect();
    let before = all[..at].iter().filter(|c| there.contains(c)).count() as i64;
    // Standing between two that are alive, the one after is the first step on.
    let from = if there.contains(&id) || step <= 0 {
        before
    } else {
        before - 1
    };
    let to = (from + step).rem_euclid(alive.len() as i64);
    alive.get(to as usize).copied()
}

/// The channel a number names: the one its list gives that number, or else the one at that place.
pub fn numbered(order: &[(i64, Option<i64>)], number: i64) -> Option<i64> {
    let given = order.iter().find(|(_, n)| *n == Some(number));
    let placed = || order.get(usize::try_from(number - 1).ok()?);
    given.or_else(placed).map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_and_down_go_round_the_ends_and_past_the_dead() {
        let all = [1, 2, 3, 4, 5];
        let alive = [1, 2, 4, 5];
        assert_eq!(beside(&all, &alive, 1, 1), Some(2));
        assert_eq!(beside(&all, &alive, 2, 1), Some(4));
        assert_eq!(beside(&all, &alive, 4, -1), Some(2));
        assert_eq!(beside(&all, &alive, 1, -1), Some(5));
        assert_eq!(beside(&all, &alive, 5, 1), Some(1));
        assert_eq!(beside(&all, &alive, 1, 6), Some(4));
        assert_eq!(
            beside(&all, &alive, 4, 0),
            Some(4),
            "pressed there and back"
        );
    }

    #[test]
    fn from_a_dead_channel_it_goes_to_the_next_and_not_to_the_first() {
        let all = [1, 2, 3, 4, 5];
        let alive = [1, 2, 4, 5];
        assert_eq!(beside(&all, &alive, 3, 1), Some(4));
        assert_eq!(beside(&all, &alive, 3, 2), Some(5));
        assert_eq!(beside(&all, &alive, 3, -1), Some(2));
        // The last, and the first.
        assert_eq!(beside(&all, &[1, 2, 3, 4], 5, 1), Some(1));
        assert_eq!(beside(&all, &[1, 2, 3, 4], 5, -1), Some(4));
        assert_eq!(beside(&all, &[2, 3, 4, 5], 1, -1), Some(5));
        assert_eq!(beside(&all, &[2, 3, 4, 5], 1, 1), Some(2));
    }

    #[test]
    fn a_list_without_it_gives_its_first_and_a_dead_list_is_still_walked() {
        assert_eq!(beside(&[4, 5], &[4, 5], 9, 1), Some(4));
        assert_eq!(beside(&[4, 5, 6], &[], 5, 1), Some(6));
        assert_eq!(beside(&[], &[], 5, 1), None);
    }

    #[test]
    fn a_number_is_the_lists_own_before_it_is_a_place() {
        let order = [(70, Some(101)), (71, Some(2)), (72, None)];
        assert_eq!(numbered(&order, 101), Some(70));
        assert_eq!(numbered(&order, 2), Some(71));
        assert_eq!(numbered(&order, 3), Some(72));
        assert_eq!(numbered(&order, 1), Some(70));
        assert_eq!(numbered(&order, 0), None);
        assert_eq!(numbered(&order, 9), None);
    }
}
