//! The watched mark drawn into a thumbnail (docs/specs/shell-extension.md): a white tick on a dark disc in the bottom
//! right corner, on premultiplied BGRA pixels, top row first. It stands in for an icon overlay, which Explorer has no
//! slot for on most PCs.

/// Draws the mark into `pixels` (`width` x `height`, premultiplied BGRA as u32: 0xAARRGGBB).
pub fn draw(pixels: &mut [u32], width: usize, height: usize) {
    if width < 16 || height < 16 || pixels.len() < width * height {
        return;
    }
    let r = (width.min(height) as f64 / 7.0).max(6.0);
    let (cx, cy) = (width as f64 - r * 1.35, height as f64 - r * 1.35);
    // The tick: two strokes, as fractions of the disc's radius from its centre.
    let tick = [((-0.45, 0.05), (-0.1, 0.4)), ((-0.1, 0.4), (0.5, -0.3))];
    let thickness = r * 0.18;
    for y in 0..height {
        for x in 0..width {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let disc = (r + 0.5 - d).clamp(0.0, 1.0);
            if disc == 0.0 {
                continue;
            }
            let on_tick = tick.iter().any(|&((ax, ay), (bx, by))| {
                let (ax, ay, bx, by) = (cx + ax * r, cy + ay * r, cx + bx * r, cy + by * r);
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                let (qx, qy) = (ax + t * dx, ay + t * dy);
                ((px - qx).powi(2) + (py - qy).powi(2)).sqrt() <= thickness
            });
            // The disc is black at 80%, the tick white; both blended over what is there.
            let (colour, alpha) = if on_tick { (1.0, 1.0) } else { (0.0, 0.8) };
            let a = alpha * disc;
            let p = &mut pixels[y * width + x];
            let blend = |under: u32, shift: u32, over: f64| {
                let u = ((under >> shift) & 0xff) as f64;
                ((over * 255.0 * a + u * (1.0 - a)).round() as u32).min(255) << shift
            };
            let under = *p;
            *p = blend(under, 24, 1.0)
                | blend(under, 16, colour)
                | blend(under, 8, colour)
                | blend(under, 0, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_sits_in_the_bottom_right_and_leaves_the_rest() {
        let (w, h) = (64usize, 96usize);
        let mut px = vec![0xff3366ccu32; w * h];
        draw(&mut px, w, h);
        assert_eq!(px[0], 0xff3366cc, "the top left is untouched");
        assert_eq!(
            px[(h / 2) * w + w / 2],
            0xff3366cc,
            "the middle is untouched"
        );
        let changed = px.iter().filter(|p| **p != 0xff3366cc).count();
        assert!((100..1500).contains(&changed), "{changed} pixels marked");
        let r = (w.min(h) as f64 / 7.0).max(6.0);
        let centre = ((h as f64 - r * 1.35) as usize) * w + (w as f64 - r * 1.35) as usize;
        let lum = |p: u32| ((p >> 16) & 0xff) + ((p >> 8) & 0xff) + (p & 0xff);
        // Above the centre, inside the disc and clear of the tick: dark.
        let above = centre - (r * 0.6) as usize * w;
        assert!(px[above] != 0xff3366cc && lum(px[above]) < 200, "dark disc");
        // On the tick's long stroke: white.
        let on_tick = centre - (r * 0.1) as usize * w + (r * 0.2) as usize;
        assert!(lum(px[on_tick]) > 600, "white tick");
        let mut tiny = vec![7u32; 8 * 8];
        draw(&mut tiny, 8, 8);
        assert!(tiny.iter().all(|p| *p == 7), "too small to mark");
    }
}
