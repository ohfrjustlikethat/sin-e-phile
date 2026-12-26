//! What a picture is and how large, from its first bytes: a page has its place in a long scroll before it is read.

use std::io::Cursor;

/// How much of a file says how large the picture is. A photograph's own notes can come first and be long.
pub const HEAD: u64 = 256 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

/// The kind of picture, whatever its name says.
pub fn mime(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"GIF8") {
        Some("image/gif")
    } else if head.len() > 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some("image/webp")
    } else if head.starts_with(b"BM") {
        Some("image/bmp")
    } else if head.len() > 12
        && &head[4..8] == b"ftyp"
        && [b"avif", b"avis"]
            .iter()
            .any(|b| head[8..head.len().min(64)].windows(4).any(|w| w == *b))
    {
        Some("image/avif")
    } else {
        None
    }
}

/// Its kind and size. `None` when it is no picture, or says nothing of its size in what is here.
pub fn shape(head: &[u8]) -> Option<Shape> {
    let mime = mime(head)?;
    let (width, height) = match mime {
        "image/avif" => avif(head)?,
        _ => {
            let (w, h) = image::ImageReader::new(Cursor::new(head))
                .with_guessed_format()
                .ok()?
                .into_dimensions()
                .ok()?;
            // A photograph held on its side says so, and is shown upright.
            if mime == "image/jpeg" && turned(head) {
                (h, w)
            } else {
                (w, h)
            }
        }
    };
    (width > 0 && height > 0).then_some(Shape {
        mime,
        width,
        height,
    })
}

/// An AVIF's size is in its `ispe` box: a version, then width and height.
fn avif(head: &[u8]) -> Option<(u32, u32)> {
    let at = head.windows(4).position(|w| w == b"ispe")? + 8;
    let number = |at: usize| {
        head.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_be_bytes)
    };
    Some((number(at)?, number(at + 4)?))
}

/// Whether a JPEG's orientation note says it lies on its side (5 to 8).
fn turned(head: &[u8]) -> bool {
    let Some(at) = head
        .windows(6)
        .position(|w| w == b"Exif\0\0")
        .map(|at| at + 6)
    else {
        return false;
    };
    let tiff = &head[at..];
    let big = tiff.starts_with(b"MM");
    let two = |at: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let four = |at: usize| -> Option<u32> {
        let b: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let found = (|| {
        let first = four(4)? as usize;
        (0..usize::from(two(first)?))
            .map(|i| first.saturating_add(2 + i * 12))
            .find(|e| two(*e) == Some(0x0112))
            .and_then(|e| two(e + 8))
    })();
    matches!(found, Some(5..=8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};

    fn made(format: ImageFormat, w: u32, h: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        RgbImage::new(w, h).write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_picture_says_its_size_from_its_first_bytes() {
        for (format, mime) in [
            (ImageFormat::Jpeg, "image/jpeg"),
            (ImageFormat::Png, "image/png"),
            (ImageFormat::WebP, "image/webp"),
            (ImageFormat::Gif, "image/gif"),
            (ImageFormat::Bmp, "image/bmp"),
        ] {
            let bytes = made(format, 120, 900);
            let head = &bytes[..bytes.len().min(700)];
            assert_eq!(
                shape(head),
                Some(Shape {
                    mime,
                    width: 120,
                    height: 900
                }),
                "{mime}"
            );
        }
        assert_eq!(shape(b"not a picture"), None);
        assert_eq!(shape(b""), None);
        assert_eq!(shape(b"\xff\xd8\xff"), None);
    }

    #[test]
    fn an_avif_says_its_size_too() {
        let mut head = b"\0\0\0\x1cftypavif\0\0\0\0mif1avifmiaf".to_vec();
        head.extend(b"\0\0\0\x14ispe\0\0\0\0\0\0\x03\x20\0\0\x04\xb0");
        assert_eq!(
            shape(&head),
            Some(Shape {
                mime: "image/avif",
                width: 800,
                height: 1200
            })
        );
        assert_eq!(shape(&head[..40]), None);
    }

    #[test]
    fn a_photograph_on_its_side_is_measured_upright() {
        let mut bytes = made(ImageFormat::Jpeg, 300, 200);
        let mut note = b"\xff\xe1\0\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec();
        let size = (note.len() - 2) as u16;
        note[2..4].copy_from_slice(&size.to_be_bytes());
        bytes.splice(2..2, note);
        assert_eq!(shape(&bytes).map(|s| (s.width, s.height)), Some((200, 300)));
    }
}
