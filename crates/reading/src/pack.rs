//! Pages that came one at a time, made a book of: a CBZ, which is a zip of pictures. They are stored as they are,
//! because a picture does not get smaller.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::picture;

pub struct Pack {
    zip: ZipWriter<BufWriter<File>>,
    pages: usize,
}

impl Pack {
    pub fn new(path: &Path) -> io::Result<Self> {
        Ok(Self {
            zip: ZipWriter::new(BufWriter::new(File::create(path)?)),
            pages: 0,
        })
    }

    /// The next page. `false`, and nothing added, for something that is no picture: a page saying "not found", say.
    pub fn add(&mut self, page: &[u8]) -> io::Result<bool> {
        let Some(mime) = picture::mime(page) else {
            return Ok(false);
        };
        self.pages += 1;
        let kind = mime.rsplit('/').next().unwrap_or("jpeg");
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        self.zip
            .start_file(format!("{:04}.{kind}", self.pages), stored)?;
        self.zip.write_all(page)?;
        Ok(true)
    }

    /// Close the book. Returns how many pages it has.
    pub fn finish(self) -> io::Result<usize> {
        self.zip
            .finish()?
            .into_inner()
            .map_err(|e| e.into_error())?
            .sync_all()?;
        Ok(self.pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{open, Book};

    #[test]
    fn pages_put_together_open_as_a_book_in_their_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.cbz");
        let png = |width: u32| {
            let mut out = io::Cursor::new(Vec::new());
            let page = image::GrayImage::new(width, 30);
            page.write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let mut pack = Pack::new(&path).unwrap();
        for width in 1..=12 {
            assert!(pack.add(&png(width)).unwrap());
        }
        assert!(!pack.add(b"<html>Not found</html>").unwrap());
        assert_eq!(pack.finish().unwrap(), 12);
        let Ok(Book::Pictures(book)) = open(&path, dir.path()) else {
            panic!("it opens")
        };
        let widths: Vec<u32> = (0..book.len())
            .map(|p| book.shape(p).flatten().unwrap().width)
            .collect();
        assert_eq!(widths, (1..=12).collect::<Vec<_>>());
    }
}
