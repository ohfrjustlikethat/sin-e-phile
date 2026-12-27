//! A book's cover: its first page, small, as a shelf shows it.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits};

use crate::book::Book;
use crate::info::Direction;

/// Wide enough for the largest card on a television.
pub const WIDE: u32 = 480;
const QUALITY: u8 = 84;
/// A page larger than this is not decoded: 200 megapixels is past any scan.
const MOST: u64 = 800 << 20;

/// A page as an image, whatever made it.
pub fn decoded(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST);
    reader.limits(limits);
    reader.decode().ok()
}

/// A picture no wider than `width`, as a JPEG.
pub fn reduced(page: &DynamicImage, width: u32) -> Option<Vec<u8>> {
    let height = u64::from(page.height()) * u64::from(width) / u64::from(page.width().max(1));
    let small = if page.width() > width {
        page.resize_exact(width, (height as u32).max(1), FilterType::Triangle)
    } else {
        page.clone()
    };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode_image(&small.to_rgb8())
        .ok()?;
    Some(out)
}

/// The front of a cover scanned open: its front is the right half, or the left of a book read from right to left.
fn front(page: DynamicImage, direction: Direction) -> DynamicImage {
    let (w, h) = (page.width(), page.height());
    if w * 10 < h * 11 {
        return page;
    }
    let x = match direction {
        Direction::LeftToRight => w - w / 2,
        Direction::RightToLeft => 0,
    };
    page.crop_imm(x, 0, w / 2, h)
}

/// The top of a page that is one long strip, in a cover's shape: whole, it is a ribbon with nothing to see in it.
fn top(page: DynamicImage) -> DynamicImage {
    let (w, h) = (page.width(), page.height());
    if h <= w.saturating_mul(2) {
        return page;
    }
    page.crop_imm(0, 0, w, w + w / 2)
}

/// A book's cover as a JPEG, or `None` when it has no picture to show.
pub fn cover(book: &Book) -> Option<Vec<u8>> {
    let page = match book {
        // A damaged first page is no reason to have no cover.
        Book::Pictures(b) => (0..b.len().min(3)).find_map(|n| {
            let page = b.page(n, Some(WIDE * 2)).ok()?;
            decoded(&page.bytes).map(|p| front(p, b.info.direction.unwrap_or_default()))
        }),
        Book::Words(b) => b.front().and_then(|bytes| decoded(&bytes)),
    }?;
    reduced(&top(page), WIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_scanned_open_shows_its_front() {
        // The left half is dark and the right one light.
        let open = DynamicImage::ImageRgb8(image::RgbImage::from_fn(200, 140, |x, _| {
            image::Rgb([if x < 100 { 10 } else { 240 }; 3])
        }));
        for (direction, shade) in [(Direction::LeftToRight, 240), (Direction::RightToLeft, 10)] {
            let front = front(open.clone(), direction).to_rgb8();
            assert_eq!((front.width(), front.height()), (100, 140));
            assert_eq!(front.get_pixel(50, 70).0[0], shade);
        }
        let closed = DynamicImage::new_rgb8(100, 150);
        assert_eq!(front(closed, Direction::LeftToRight).width(), 100);
    }

    #[test]
    fn a_strips_cover_is_where_it_begins() {
        // Light where it begins, and dark from there down.
        let strip = DynamicImage::ImageRgb8(image::RgbImage::from_fn(80, 1200, |_, y| {
            image::Rgb([if y < 120 { 240 } else { 10 }; 3])
        }));
        let cover = top(strip).to_rgb8();
        assert_eq!((cover.width(), cover.height()), (80, 120));
        assert_eq!(cover.get_pixel(40, 119).0[0], 240);
        // A page of a comic, however tall, is all there.
        assert_eq!(top(DynamicImage::new_rgb8(100, 170)).height(), 170);
    }

    #[test]
    fn a_small_page_is_not_made_larger() {
        let small = reduced(&DynamicImage::new_rgb8(100, 150), WIDE).unwrap();
        assert_eq!(decoded(&small).unwrap().width(), 100);
        let large = reduced(&DynamicImage::new_rgb8(1000, 1500), WIDE).unwrap();
        let large = decoded(&large).unwrap();
        assert_eq!((large.width(), large.height()), (480, 720));
    }
}
