//! Opening a book: what it is, and what its pages are.

use std::path::Path;
use std::sync::OnceLock;

use crate::archive::{self, Files, Kind};
use crate::error::{PageError, Refusal};
use crate::info::{self, Info};
use crate::pages::{self, Mark};
use crate::picture::{self, Shape};
use crate::words::{self, Pictures, WordBook};
use crate::{epub, mobi, pdf};

/// How wide a PDF's page is drawn when nobody says: as wide as a page is on most screens.
const WIDE: u32 = 1600;
/// A page this many times as tall as it is wide is a length of a strip, which is scrolled and not turned.
const STRIP: f64 = 2.2;

pub enum Book {
    Pictures(PictureBook),
    Words(WordBook),
}

/// A book whose pages are pictures.
pub struct PictureBook {
    pub info: Info,
    /// Its chapters, when it says where they begin.
    pub marks: Vec<Mark>,
    from: From,
    /// Each page's size, found when it is first asked for.
    shapes: Vec<OnceLock<Option<Shape>>>,
}

enum From {
    /// Files of an archive or a folder, by their places in it, in reading order.
    Files(Files, Vec<usize>),
    /// Pictures of a book bound as web pages.
    Bound(Box<dyn Pictures>, Vec<String>),
    Pdf(pdf::Pdf),
}

/// A page's picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

/// Open a file or a folder. `scratch` holds what has to be unpacked, while the book is open.
pub fn open(path: &Path, scratch: &Path) -> Result<Book, Refusal> {
    if std::fs::metadata(path)?.is_dir() {
        return pictures(Files::folder(path)?).map(Book::Pictures);
    }
    match archive::kind(path)?.ok_or(Refusal::NotABook)? {
        Kind::Pdf => {
            let pdf = pdf::open(path)?;
            let shapes = vec![OnceLock::new(); pdf.sizes.len()];
            Ok(Book::Pictures(PictureBook {
                info: Info::default(),
                marks: Vec::new(),
                from: From::Pdf(pdf),
                shapes,
            }))
        }
        Kind::Mobi => mobi::open(path).map(|(bound, from)| bound_book(bound, Box::new(from))),
        kind => {
            let files = Files::archive(path, kind, scratch)?;
            if kind == Kind::Zip && epub::is_epub(&files) {
                return epub::open(path, scratch)
                    .map(|(bound, from)| bound_book(bound, Box::new(from)));
            }
            pictures(files).map(Book::Pictures)
        }
    }
}

/// A comic is often bound as a book, each page a web page with one picture on it.
fn bound_book(bound: words::Bound, from: Box<dyn Pictures>) -> Book {
    match words::only_pictures(&bound) {
        Some(names) => {
            let marks = marks(&bound, &names);
            let shapes = vec![OnceLock::new(); names.len()];
            Book::Pictures(PictureBook {
                info: bound.info,
                marks,
                from: From::Bound(from, names),
                shapes,
            })
        }
        None => Book::Words(words::read(bound, from)),
    }
}

/// The contents of a comic bound as a book, by page.
fn marks(bound: &words::Bound, names: &[String]) -> Vec<Mark> {
    let mut found: Vec<Mark> = Vec::new();
    for place in &bound.contents {
        let name = place.to.split('#').next().unwrap_or("");
        let Some(page) = bound.pages.iter().position(|p| p.name == name) else {
            continue;
        };
        // Its place among the pages that hold a picture is close to its place among all of them.
        let page = page.min(names.len().saturating_sub(1));
        if found.last().is_none_or(|m| m.page != page) {
            found.push(Mark {
                title: place.title.clone(),
                page,
            });
        }
    }
    found
}

fn pictures(files: Files) -> Result<PictureBook, Refusal> {
    let entries = files.entries();
    let mut order: Vec<usize> = (0..entries.len())
        .filter(|i| pages::is_page(&entries[*i].name) && entries[*i].size > 0)
        .collect();
    order.sort_by(|a, b| pages::in_order(&entries[*a].name, &entries[*b].name));
    if order.is_empty() {
        return Err(Refusal::Empty);
    }
    let about = entries
        .iter()
        .position(|e| pages::is_info(&e.name))
        .and_then(|i| files.read(i).ok());
    let info = about.map(|xml| info::comic_info(&xml)).unwrap_or_default();
    let mut marks: Vec<Mark> = info
        .marks
        .iter()
        .filter(|m| m.page < order.len())
        .cloned()
        .collect();
    if marks.is_empty() {
        marks = pages::chapters(order.iter().map(|i| entries[*i].name.as_str()));
    }
    let shapes = vec![OnceLock::new(); order.len()];
    Ok(PictureBook {
        info,
        marks,
        from: From::Files(files, order),
        shapes,
    })
}

impl PictureBook {
    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    /// A page's kind and size, without reading it whole. `None` while it is still being unpacked; `Some(None)` when it
    /// is no picture anyone can show.
    pub fn shape(&self, page: usize) -> Option<Option<Shape>> {
        let place = self.shapes.get(page)?;
        if let Some(known) = place.get() {
            return Some(*known);
        }
        let found = match &self.from {
            From::Pdf(pdf) => pdf.sizes.get(page).map(|(width, height)| Shape {
                mime: "image/png",
                width: *width,
                height: *height,
            }),
            From::Bound(from, names) => from
                .head(&names[page], picture::HEAD)
                .and_then(|h| picture::shape(&h)),
            From::Files(files, order) => {
                let head = files.head(order[page], picture::HEAD)?.ok()?;
                // One whose notes are longer than that is read whole.
                picture::shape(&head).or_else(|| picture::shape(&files.read(order[page]).ok()?))
            }
        };
        Some(*place.get_or_init(|| found))
    }

    /// Whether it is a strip cut into lengths, as a webtoon is: most of its first dozen pages say so.
    pub fn is_strip(&self) -> bool {
        let known: Vec<Shape> = (0..self.len().min(12))
            .filter_map(|page| self.shape(page).flatten())
            .collect();
        let long = known
            .iter()
            .filter(|s| f64::from(s.height) > f64::from(s.width) * STRIP)
            .count();
        long * 2 > known.len()
    }

    /// A page, whole. `width` is how wide it will be shown, which only a PDF needs to know.
    pub fn page(&self, page: usize, width: Option<u32>) -> Result<Picture, PageError> {
        let bytes = match &self.from {
            From::Pdf(pdf) => pdf.draw(page, width.unwrap_or(WIDE))?,
            From::Bound(from, names) => from.read(names.get(page).ok_or(PageError::None)?)?,
            From::Files(files, order) => files.read(*order.get(page).ok_or(PageError::None)?)?,
        };
        let mime = picture::mime(&bytes).ok_or(PageError::Damaged)?;
        Ok(Picture { bytes, mime })
    }

    /// A page's name in its file, for saying which one is damaged.
    pub fn name(&self, page: usize) -> Option<&str> {
        match &self.from {
            From::Files(files, order) => order.get(page).map(|i| files.entries()[*i].name.as_str()),
            From::Bound(_, names) => names.get(page).map(String::as_str),
            From::Pdf(_) => None,
        }
    }

    /// Drawn anew at every size, so that it can be zoomed without blurring.
    pub fn is_drawn(&self) -> bool {
        matches!(self.from, From::Pdf(_))
    }
}
