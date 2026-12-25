//! The thumbnail toolbar's icons (Phase 21), drawn rather than shipped: white shapes on transparency, smoothed by
//! sampling each pixel sixteen times, so they stay crisp at any size Windows asks for.

/// One of the toolbar's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Play,
    Pause,
    Back,
    Forward,
}

/// Whether the point (x, y), both 0 to 1 across the icon, is inside the glyph.
fn inside(glyph: Glyph, x: f64, y: f64) -> bool {
    // A triangle pointing right with its left edge at `left`, `width` wide, spanning 0.2 to 0.8 in height.
    let right_triangle = |left: f64, width: f64| {
        let (top, bottom) = (0.2, 0.8);
        if x < left || x > left + width || y < top || y > bottom {
            return false;
        }
        let half = (bottom - top) / 2.0;
        let from_middle = (y - 0.5).abs();
        x - left <= width * (1.0 - from_middle / half)
    };
    match glyph {
        Glyph::Play => right_triangle(0.3, 0.45),
        Glyph::Pause => {
            (0.25..=0.43).contains(&x) && (0.2..=0.8).contains(&y)
                || (0.57..=0.75).contains(&x) && (0.2..=0.8).contains(&y)
        }
        Glyph::Forward => right_triangle(0.12, 0.38) || right_triangle(0.5, 0.38),
        Glyph::Back => inside(Glyph::Forward, 1.0 - x, y),
    }
}

/// The glyph as `size` x `size` premultiplied ARGB pixels, top row first: white, its alpha the share of the pixel the
/// shape covers.
pub fn pixels(glyph: Glyph, size: u32) -> Vec<u32> {
    const N: u32 = 4;
    let mut out = Vec::with_capacity((size * size) as usize);
    for py in 0..size {
        for px in 0..size {
            let mut hits = 0;
            for sy in 0..N {
                for sx in 0..N {
                    let x = (px as f64 + (sx as f64 + 0.5) / N as f64) / size as f64;
                    let y = (py as f64 + (sy as f64 + 0.5) / N as f64) / size as f64;
                    if inside(glyph, x, y) {
                        hits += 1;
                    }
                }
            }
            let a = hits * 255 / (N * N);
            out.push((a << 24) | (a << 16) | (a << 8) | a);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(p: u32) -> u32 {
        p >> 24
    }

    #[test]
    fn each_glyph_is_a_white_shape_on_transparency() {
        for g in [Glyph::Play, Glyph::Pause, Glyph::Back, Glyph::Forward] {
            let px = pixels(g, 32);
            assert_eq!(px.len(), 32 * 32);
            assert_eq!(alpha(px[0]), 0, "{g:?}: a corner is transparent");
            let covered = px.iter().filter(|p| alpha(**p) > 0).count();
            assert!(
                (150..700).contains(&covered),
                "{g:?}: {covered} pixels drawn"
            );
            assert!(
                px.iter().all(|p| (p >> 16) & 0xff == alpha(*p)),
                "{g:?}: premultiplied white"
            );
        }
    }

    #[test]
    fn back_mirrors_forward_and_play_points_right() {
        let (f, b) = (pixels(Glyph::Forward, 32), pixels(Glyph::Back, 32));
        for y in 0..32 {
            for x in 0..32 {
                assert_eq!(f[y * 32 + x], b[y * 32 + (31 - x)]);
            }
        }
        let play = pixels(Glyph::Play, 32);
        let column = |x: usize| (0..32).filter(|y| alpha(play[y * 32 + x]) > 128).count();
        assert!(
            column(11) > column(20),
            "wide at the left, pointed at the right"
        );
    }
}
