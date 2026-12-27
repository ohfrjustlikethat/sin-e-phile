//! A book of words, whatever it was bound as: parts to be read one after another, a list of what is in it, and pictures.
//!
//! A place in it is a number of characters from the start, white space between words counted as one. It means the same
//! place in any size of type on any screen, and the same share of the book as any page number.

use std::collections::HashMap;

use crate::clean::{self, Places, Shown, Styles};
use crate::error::PageError;
use crate::info::Info;
use crate::picture;

/// A web page of a book, by its name inside.
#[derive(Debug, Clone, Default)]
pub struct Page {
    pub name: String,
    pub html: String,
}

/// A line of the contents, and where it leads: a page's name, with `#anchor` when it is not its start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub title: String,
    pub to: String,
    /// How far it is set in: 0 for a part or chapter, 1 for what is in it.
    pub deep: u8,
}

/// A book as its file has it, before it is read.
#[derive(Debug, Default)]
pub struct Bound {
    pub pages: Vec<Page>,
    pub sheets: Vec<String>,
    pub contents: Vec<Place>,
    pub cover: Option<String>,
    pub info: Info,
    /// Its pages are laid out by the publisher, each the size of the screen.
    pub fixed: bool,
}

/// Where a book's pictures are read from, by name.
pub trait Pictures: Send + Sync {
    fn read(&self, name: &str) -> Result<Vec<u8>, PageError>;
    fn head(&self, name: &str, most: u64) -> Option<Vec<u8>>;
}

/// Something to read from its first line to its last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub html: String,
    /// Characters before it, and in it.
    pub start: usize,
    pub chars: usize,
}

/// A line of the contents, placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    pub at: usize,
    pub part: usize,
    pub deep: u8,
}

pub struct WordBook {
    pub parts: Vec<Part>,
    pub chapters: Vec<Chapter>,
    pub chars: usize,
    pub info: Info,
    pub cover: Option<String>,
    names: Vec<String>,
    from: Box<dyn Pictures>,
}

impl std::fmt::Debug for WordBook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WordBook")
            .field("parts", &self.parts.len())
            .field("chars", &self.chars)
            .finish()
    }
}

impl WordBook {
    pub fn picture(&self, number: usize) -> Result<Vec<u8>, PageError> {
        self.from
            .read(self.names.get(number).ok_or(PageError::None)?)
    }

    /// Its cover: the one it names, or a picture standing upright near its start.
    pub fn front(&self) -> Option<Vec<u8>> {
        let named = self.cover.as_deref().and_then(|n| self.from.read(n).ok());
        named
            .filter(|bytes| picture::shape(bytes).is_some())
            .or_else(|| {
                self.names.iter().take(3).find_map(|n| {
                    let bytes = self.from.read(n).ok()?;
                    let shape = picture::shape(&bytes)?;
                    (shape.height > shape.width && shape.width >= 200).then_some(bytes)
                })
            })
    }
}

/// What the pages of a book show and lead to, as they are cleaned.
struct Reading<'a> {
    from: &'a dyn Pictures,
    page: &'a str,
    /// Pages by name, for links.
    places: &'a HashMap<&'a str, usize>,
    names: &'a mut Vec<String>,
    shown: &'a mut HashMap<String, Option<Shown>>,
}

impl Places for Reading<'_> {
    fn picture(&mut self, address: &str) -> Option<Shown> {
        let name = crate::epub::within(self.page, address);
        if let Some(known) = self.shown.get(&name) {
            return *known;
        }
        let shape = self
            .from
            .head(&name, picture::HEAD)
            .and_then(|head| picture::shape(&head));
        let shown = shape.map(|s| {
            self.names.push(name.clone());
            Shown {
                number: self.names.len() - 1,
                width: s.width,
                height: s.height,
            }
        });
        self.shown.insert(name, shown);
        shown
    }

    fn link(&mut self, address: &str) -> Option<String> {
        if address.contains("://") || address.starts_with("mailto:") {
            return None;
        }
        let to = crate::epub::within(self.page, address);
        let (name, anchor) = to
            .split_once('#')
            .map_or((to.as_str(), None), |(n, a)| (n, Some(a)));
        let part = self.places.get(name)?;
        Some(anchor.map_or(part.to_string(), |a| {
            format!("{part}:{}", clean::id(*part, a))
        }))
    }
}

/// Read a book: every page cleaned, the contents placed.
pub fn read(bound: Bound, from: Box<dyn Pictures>) -> WordBook {
    let styles = Styles::read(&bound.sheets);
    let places: HashMap<&str, usize> = bound
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.as_str(), i))
        .collect();
    let (mut names, mut shown) = (Vec::new(), HashMap::new());
    let (mut parts, mut anchors, mut chars) = (Vec::new(), HashMap::new(), 0);
    for (i, page) in bound.pages.iter().enumerate() {
        let mut reading = Reading {
            from: from.as_ref(),
            page: &page.name,
            places: &places,
            names: &mut names,
            shown: &mut shown,
        };
        let cleaned = clean::clean(&page.html, i, &styles, &mut reading);
        for (anchor, at) in cleaned.anchors {
            anchors.entry((i, anchor)).or_insert(chars + at);
        }
        parts.push(Part {
            html: cleaned.html,
            start: chars,
            chars: cleaned.chars,
        });
        // A page of nothing but a picture still takes a moment to look at, and is somewhere to be.
        chars += cleaned.chars.max(cleaned.pictures.min(1));
    }
    let mut chapters: Vec<Chapter> = Vec::new();
    for place in &bound.contents {
        let (name, anchor) = place
            .to
            .split_once('#')
            .map_or((place.to.as_str(), None), |(n, a)| (n, Some(a)));
        let Some(part) = places.get(name).copied() else {
            continue;
        };
        let at = anchor
            .and_then(|a| anchors.get(&(part, a.to_owned())).copied())
            .unwrap_or(parts[part].start);
        chapters.push(Chapter {
            title: place.title.clone(),
            at,
            part,
            deep: place.deep.min(3),
        });
    }
    WordBook {
        parts,
        chapters,
        chars,
        info: bound.info,
        cover: bound.cover,
        names,
        from,
    }
}

/// The picture that is all there is on each page, for a comic bound as a book: `None` when any page has words, or no
/// picture. A blank page or two, and one with a few words about who made it, are let through.
pub fn only_pictures(bound: &Bound) -> Option<Vec<String>> {
    struct Seen<'a>(&'a str, Vec<String>);
    impl Places for Seen<'_> {
        fn picture(&mut self, address: &str) -> Option<Shown> {
            self.1.push(crate::epub::within(self.0, address));
            Some(Shown {
                number: 0,
                width: 1,
                height: 1,
            })
        }
        fn link(&mut self, _: &str) -> Option<String> {
            None
        }
    }
    let (mut pictures, mut others) = (Vec::new(), 0);
    let styles = Styles::default();
    for page in &bound.pages {
        // A page that is a drawing by itself.
        let mut seen = Seen(&page.name, Vec::new());
        let cleaned = clean::clean(&page.html, 0, &styles, &mut seen);
        match seen.1.as_slice() {
            [one] if cleaned.chars < 40 => pictures.push(one.clone()),
            _ if cleaned.chars < 400 => others += 1,
            _ => return None,
        }
    }
    (pictures.len() >= 3 && others * 10 <= bound.pages.len().max(10)).then_some(pictures)
}
