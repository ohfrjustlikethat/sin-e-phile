//! A picture's print: 64 bits, each saying whether a spot is brighter than the one to its right (a difference hash),
//! and which of them could be told at all. A flat wall says nothing, and saying so is what keeps two dark shots from
//! matching each other.
//!
//! Beside it, how plain the picture is: credits are letters on one flat colour, and hardly any scene is.

/// Pictures a second.
pub const PER_SECOND: usize = 4;
/// The small grey picture a print is made from, as FFmpeg scales it.
pub const WIDTH: usize = 36;
pub const HEIGHT: usize = 32;
pub const BYTES: usize = WIDTH * HEIGHT;

/// The print looks at spots of four by four: nine across and eight down.
const SPOT: usize = 4;
const ACROSS: usize = WIDTH / SPOT;
const DOWN: usize = HEIGHT / SPOT;
/// The difference in brightness that counts as one.
const TOLD: i32 = 2;
/// The fewest spots two pictures must both tell before they can be compared.
const ENOUGH: u32 = 12;
/// Two pictures of which one tells less than this share of what the other does are different ones, however well the few
/// spots they both tell agree: a scene, laid against one that is fading in.
const LOPSIDED: f32 = 0.35;
/// How far from the picture's commonest brightness still counts as the same flat colour.
const FLAT: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub bits: u64,
    pub told: u64,
    /// How much of the picture is one flat colour, in hundredths.
    pub plain: u8,
}

impl Look {
    /// From a grey picture of [`BYTES`] bytes.
    pub fn of(picture: &[u8; BYTES]) -> Self {
        let mut spots = [[0i32; ACROSS]; DOWN];
        let mut levels = [0usize; 256];
        for (i, &p) in picture.iter().enumerate() {
            spots[i / WIDTH / SPOT][i % WIDTH / SPOT] += i32::from(p);
            levels[usize::from(p)] += 1;
        }
        let (mut bits, mut told) = (0u64, 0u64);
        for row in &spots {
            for pair in row.windows(2) {
                // Rounded to one brightness, so that a whole step of difference is needed.
                let by = (pair[0] + 8) / 16 - (pair[1] + 8) / 16;
                bits = bits << 1 | u64::from(by > 0);
                told = told << 1 | u64::from(by.abs() >= TOLD);
            }
        }
        let common = (0..256).max_by_key(|&l| levels[l]).unwrap_or(0);
        let flat: usize = levels[common.saturating_sub(FLAT)..=(common + FLAT).min(255)]
            .iter()
            .sum();
        Self {
            bits,
            told,
            plain: (flat * 100 / BYTES) as u8,
        }
    }

    /// Black, or a blank wall: nothing in it to compare.
    pub fn blank(&self) -> bool {
        self.told.count_ones() < ENOUGH
    }

    /// A black screen, or another empty one.
    pub fn black(&self) -> bool {
        self.blank() && self.plain >= 97
    }

    /// How far apart two pictures are, of 64: 32 is unrelated. `None` where they cannot be compared.
    pub fn apart(&self, other: &Self) -> Option<i32> {
        let both = self.told & other.told;
        let n = both.count_ones();
        let (x, y) = (self.told.count_ones(), other.told.count_ones());
        (n >= ENOUGH && x.min(y) as f32 >= x.max(y) as f32 * LOPSIDED)
            .then(|| ((self.bits ^ other.bits) & both).count_ones() as i32 * 64 / n as i32)
    }
}

/// The prints of a run of grey pictures, as FFmpeg writes them one after another.
pub fn looks(pictures: &[u8]) -> Vec<Look> {
    pictures
        .as_chunks::<BYTES>()
        .0
        .iter()
        .map(Look::of)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(f: impl Fn(usize, usize) -> u8) -> [u8; BYTES] {
        std::array::from_fn(|i| f(i % WIDTH, i / WIDTH))
    }

    #[test]
    fn a_brighter_copy_is_the_same_and_a_mirrored_one_is_not() {
        let shot = picture(|x, y| (x * 5 + y) as u8);
        let brighter = picture(|x, y| (x * 5 + y) as u8 + 40);
        let mirrored = picture(|x, y| ((WIDTH - 1 - x) * 5 + y) as u8);
        let look = Look::of(&shot);
        assert_eq!(look.apart(&Look::of(&brighter)), Some(0));
        assert_eq!(look.apart(&Look::of(&mirrored)), Some(64));
    }

    #[test]
    fn a_blank_picture_is_compared_with_nothing() {
        let blank = Look::of(&[12; BYTES]);
        assert!(blank.blank());
        assert_eq!(blank.apart(&Look::of(&picture(|x, _| x as u8 * 5))), None);
    }

    #[test]
    fn a_scene_is_not_the_one_still_fading_in() {
        let shot = Look::of(&picture(|x, y| (x * 5 + y) as u8));
        // The same slope in its top two rows only: what little can be told agrees, and most of it cannot be.
        let dim = Look::of(&picture(|x, y| if y < 8 { (x * 5) as u8 } else { 90 }));
        assert!(!dim.blank());
        assert_eq!(shot.apart(&dim), None);
        assert_eq!(shot.apart(&shot), Some(0));
    }

    #[test]
    fn letters_on_black_are_plain_and_a_scene_is_not() {
        let credits = picture(|x, y| {
            if y % 8 == 3 && (10..26).contains(&x) {
                200
            } else {
                16
            }
        });
        let scene = picture(|x, y| (x * 5 + y * 2) as u8);
        assert!(Look::of(&credits).plain >= 90);
        assert!(Look::of(&scene).plain < 20);
    }
}
