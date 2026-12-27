//! How far apart two words are: how many letters dropped, added, changed or swapped with their neighbour.

/// The longest word compared; a longer one is near nothing.
pub const LONGEST: usize = 24;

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

    #[test]
    fn an_edit_is_a_letter_dropped_added_changed_or_swapped() {
        let d = |a: &str, b: &str| distance(a.as_bytes(), b.as_bytes(), 2);
        assert_eq!(d("samurai", "samurai"), Some(0));
        assert_eq!(d("samuri", "samurai"), Some(1));
        assert_eq!(d("samurais", "samurai"), Some(1));
        assert_eq!(d("samurei", "samurai"), Some(1));
        assert_eq!(d("smaurai", "samurai"), Some(1));
        assert_eq!(d("smuarei", "samurai"), None);
        let long = "a".repeat(LONGEST + 1);
        assert_eq!(d(&long, &long), None);
    }
}
