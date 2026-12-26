//! EPUB: a zip of web pages, with a file that says what they are and in what order (its package, the `.opf`).
//!
//! A book of words is put together from its pages (`words.rs`). A comic published this way has pages that hold one
//! picture each and nothing else, whatever the package says of them, and is opened as pictures.
//!
//! One that was sold with DRM says so in a file beside it, and is refused (ADR-0044): nothing here decrypts anything.

use std::collections::HashMap;
use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::archive::{Files, Kind};
use crate::error::{PageError, Refusal};
use crate::info::{decoded, number, unescaped, Direction, Role};
use crate::words::{Bound, Page, Pictures, Place};

/// A single web page of a book is never larger.
const MOST_PAGE: usize = 24 << 20;

/// The book's own files, by their names inside it.
pub struct Epub {
    files: Files,
    by_name: HashMap<String, usize>,
}

impl Pictures for Epub {
    fn read(&self, name: &str) -> Result<Vec<u8>, PageError> {
        self.files
            .read(*self.by_name.get(name).ok_or(PageError::None)?)
    }

    fn head(&self, name: &str, most: u64) -> Option<Vec<u8>> {
        self.files.head(*self.by_name.get(name)?, most)?.ok()
    }
}

impl Epub {
    fn text(&self, name: &str) -> Option<String> {
        self.read(name)
            .ok()
            .filter(|b| b.len() <= MOST_PAGE)
            .map(|b| decoded(&b))
    }
}

/// Whether an archive is an EPUB, whatever its name.
pub fn is_epub(files: &Files) -> bool {
    files
        .entries()
        .iter()
        .any(|e| e.name.eq_ignore_ascii_case("META-INF/container.xml"))
}

pub fn open(path: &Path, scratch: &Path) -> Result<(Bound, Epub), Refusal> {
    let files = Files::archive(path, Kind::Zip, scratch)?;
    let by_name = files
        .entries()
        .iter()
        .enumerate()
        .map(|(i, e)| (e.name.clone(), i))
        .collect();
    let book = Epub { files, by_name };
    if let Some(shop) = locked(&book) {
        return Err(Refusal::Drm(shop));
    }
    let container = book.text("META-INF/container.xml").or_else(|| {
        let name = book
            .by_name
            .keys()
            .find(|n| n.eq_ignore_ascii_case("META-INF/container.xml"))?
            .clone();
        book.text(&name)
    });
    let named = container.and_then(|xml| {
        tags(&xml)
            .find(|(name, _)| name == "rootfile")
            .and_then(|(_, of)| of.get("full-path").cloned())
    });
    // A container that names nothing that is there: the package is looked for.
    let package = named.filter(|n| book.by_name.contains_key(n)).or_else(|| {
        book.by_name
            .keys()
            .find(|n| n.to_ascii_lowercase().ends_with(".opf"))
            .cloned()
    });
    let package = package.ok_or(Refusal::Damaged)?;
    let xml = book.text(&package).ok_or(Refusal::Damaged)?;
    let bound = bind(&book, &package, &xml);
    if bound.pages.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok((bound, book))
}

/// Which DRM it was sold with, if any. An `encryption.xml` alone is no sign of it: publishers scramble the fonts they
/// were licensed, which the standard describes openly, and this app uses its own.
fn locked(book: &Epub) -> Option<&'static str> {
    let has = |name: &str| book.by_name.keys().any(|n| n.eq_ignore_ascii_case(name));
    if has("META-INF/license.lcpl") {
        return Some("Readium LCP");
    }
    if has("META-INF/sinf.xml") {
        return Some("Apple FairPlay");
    }
    let xml = book.text("META-INF/encryption.xml");
    // The two ways of scrambling a font, by the end of their names.
    let scrambled = ["/2008/embedding", "/pdf/enc#RC"];
    let locks = xml.is_some_and(|xml| {
        tags(&xml).any(|(name, of)| {
            // The method for the key itself is of the DRM's own envelope, and says the same.
            name == "EncryptionMethod"
                && of
                    .get("Algorithm")
                    .is_some_and(|a| !scrambled.iter().any(|s| a.ends_with(s)))
        })
    });
    (locks || has("META-INF/rights.xml")).then_some("Adobe ADEPT")
}

type Attributes = HashMap<String, String>;

/// Every element's own name and attributes, prefixes left off. Stops where the XML breaks.
fn tags(xml: &str) -> impl Iterator<Item = (String, Attributes)> + '_ {
    let mut reader = lenient(xml);
    std::iter::from_fn(move || loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => return Some(read(&tag)),
            Ok(Event::Eof) | Err(_) => return None,
            Ok(_) => {}
        }
    })
}

fn lenient(xml: &str) -> Reader<&[u8]> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_dangling_amp = true;
    reader.config_mut().allow_unmatched_ends = true;
    reader
}

fn read(tag: &BytesStart<'_>) -> (String, Attributes) {
    let name = String::from_utf8_lossy(tag.local_name().as_ref()).into_owned();
    let of = tag
        .attributes()
        .with_checks(false)
        .flatten()
        .map(|a| {
            (
                String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned(),
                unescaped(&String::from_utf8_lossy(&a.value)),
            )
        })
        .collect();
    (name, of)
}

#[derive(Default)]
struct Item {
    href: String,
    kind: String,
    properties: String,
}

fn bind(book: &Epub, package: &str, xml: &str) -> Bound {
    let mut bound = Bound::default();
    let mut items: HashMap<String, Item> = HashMap::new();
    let mut order: Vec<(String, bool)> = Vec::new();
    let (mut contents, mut cover) = (None, None);
    let mut reader = lenient(xml);
    let (mut words, mut now) = (String::new(), (String::new(), Attributes::new()));
    // What later elements say of earlier ones: a creator's part in it, a collection's place.
    let mut refined: Vec<(String, String, String)> = Vec::new();
    let mut people: Vec<(String, String, Option<String>)> = Vec::new();
    let mut collections: Vec<(String, String)> = Vec::new();
    loop {
        let (tag, alone) = match reader.read_event() {
            Ok(Event::Start(tag)) => (read(&tag), false),
            Ok(Event::Empty(tag)) => (read(&tag), true),
            Ok(Event::Text(t)) => {
                words.push_str(&t.decode().unwrap_or_default());
                continue;
            }
            Ok(Event::CData(t)) => {
                words.push_str(&String::from_utf8_lossy(&t.into_inner()));
                continue;
            }
            Ok(Event::GeneralRef(r)) => {
                words.push_str(&unescaped(&format!("&{};", String::from_utf8_lossy(&r))));
                continue;
            }
            Ok(Event::End(tag)) => {
                let said = words.split_whitespace().collect::<Vec<_>>().join(" ");
                let of = |name: &str| now.1.get(name).cloned().unwrap_or_default();
                if !said.is_empty() && tag.local_name().as_ref() == now.0.as_bytes() {
                    match now.0.as_str() {
                        "title" if bound.info.title.is_none() => bound.info.title = Some(said),
                        "creator" => people.push((of("id"), said, now.1.get("role").cloned())),
                        "publisher" => bound.info.publisher = Some(said),
                        "language" if bound.info.language.is_none() => {
                            bound.info.language = Some(
                                said.chars()
                                    .take(2)
                                    .collect::<String>()
                                    .to_ascii_lowercase(),
                            );
                        }
                        // Some write markup into it, escaped.
                        "description" => bound.info.summary = Some(plain(&said)),
                        "subject" => bound.info.genres.push(said),
                        "date" if bound.info.year.is_none() => {
                            bound.info.year = said
                                .get(..4)
                                .and_then(|y| y.parse().ok())
                                .filter(|y| (1400..2200).contains(y))
                        }
                        "meta" => match of("property").as_str() {
                            "belongs-to-collection" => collections.push((of("id"), said)),
                            "rendition:layout" => bound.fixed = said == "pre-paginated",
                            property => refined.push((
                                of("refines").trim_start_matches('#').to_owned(),
                                property.to_owned(),
                                said,
                            )),
                        },
                        _ => {}
                    }
                }
                words.clear();
                continue;
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => continue,
        };
        words.clear();
        let of = |name: &str| tag.1.get(name).cloned().unwrap_or_default();
        match tag.0.as_str() {
            "item" => {
                let href = within(package, &of("href"));
                if of("properties").split_whitespace().any(|p| p == "nav")
                    || of("media-type") == "application/x-dtbncx+xml" && contents.is_none()
                {
                    contents = Some(href.clone());
                }
                if of("properties")
                    .split_whitespace()
                    .any(|p| p == "cover-image")
                {
                    cover = Some(href.clone());
                }
                items.insert(
                    of("id"),
                    Item {
                        href,
                        kind: of("media-type"),
                        properties: of("properties"),
                    },
                );
            }
            "itemref" => order.push((of("idref"), of("linear") == "no")),
            "spine" => {
                if of("page-progression-direction") == "rtl" {
                    bound.info.direction = Some(Direction::RightToLeft);
                }
                // Which of the files is the older kind of contents, for those that call it something else above.
                let toc = items.get(&of("toc")).map(|i| i.href.clone());
                contents = contents.or(toc);
            }
            // The older way of saying things.
            "meta" => {
                let content = of("content");
                match of("name").as_str() {
                    "cover" => {
                        cover = cover.or_else(|| {
                            items
                                .get(&content)
                                .map(|i| i.href.clone())
                                .or(Some(format!("id:{content}")))
                        })
                    }
                    "calibre:series" => bound.info.series = Some(content),
                    "calibre:series_index" => bound.info.volume = number(&content),
                    "fixed-layout" => bound.fixed |= content == "true",
                    "primary-writing-mode" if content.ends_with("-rl") => {
                        bound.info.direction = Some(Direction::RightToLeft)
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if !alone {
            now = tag;
        }
    }
    let about = |id: &str, property: &str| {
        refined
            .iter()
            .find(|(of, p, _)| of == id && p == property)
            .map(|(_, _, said)| said.clone())
    };
    for (id, name, role) in people {
        let artist = role
            .or_else(|| about(&id, "role"))
            .is_some_and(|r| ["art", "ill", "pcl", "drw"].contains(&r.as_str()));
        bound
            .info
            .people
            .push((if artist { Role::Artist } else { Role::Writer }, name));
    }
    if let Some((id, name)) = collections
        .into_iter()
        .next()
        .filter(|_| bound.info.series.is_none())
    {
        bound.info.volume = about(&id, "group-position").and_then(|n| number(&n));
        bound.info.series = Some(name);
    }
    // A cover named before the list that says which file it is.
    let cover = cover.map(|c| {
        c.strip_prefix("id:")
            .and_then(|id| items.get(id))
            .map_or(c.clone(), |i| i.href.clone())
    });
    bound.cover = cover.filter(|c| book.by_name.contains_key(c));

    let mut sheets: Vec<&Item> = items.values().filter(|i| i.kind == "text/css").collect();
    sheets.sort_by(|a, b| a.href.cmp(&b.href));
    bound.sheets = sheets.iter().filter_map(|i| book.text(&i.href)).collect();
    for (id, aside) in order {
        let Some(item) = items.get(&id) else { continue };
        let html = item.kind == "application/xhtml+xml"
            || item.kind == "text/html"
            || item.kind == "image/svg+xml";
        // The contents page is shown by the app, as its own list.
        let listed = item.properties.split_whitespace().any(|p| p == "nav") && aside;
        if html && !listed {
            if let Some(html) = book.text(&item.href) {
                bound.pages.push(Page {
                    name: item.href.clone(),
                    html,
                });
            }
        }
    }
    bound.contents = contents
        .and_then(|name| Some(listed(&name, &book.text(&name)?)))
        .unwrap_or_default();
    bound
}

/// The table of contents: EPUB 3's list of links, or the `ncx` of EPUB 2.
fn listed(name: &str, xml: &str) -> Vec<Place> {
    let mut found: Vec<Place> = Vec::new();
    let mut reader = lenient(xml);
    let (mut deep, mut words, mut to, mut inside) = (0u8, String::new(), None::<String>, false);
    // An `ncx` also lists the pages of the printed book, and its pictures.
    let mut aside = false;
    let ncx = name.to_ascii_lowercase().ends_with(".ncx")
        || xml.contains("<navMap")
        || xml.contains(":navMap");
    let mut place = |title: &str, to: &str, deep: u8| {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if !title.is_empty() {
            found.push(Place {
                title,
                to: within(name, to),
                deep: deep.saturating_sub(1),
            });
        }
    };
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                let (tag, of) = read(&tag);
                match tag.as_str() {
                    "navPoint" => deep = deep.saturating_add(1),
                    "pageList" | "navList" => aside = true,
                    // Of a page's several lists, the one that is the contents: `epub:type="toc"`.
                    "nav" => inside = of.get("type").is_none_or(|t| t.contains("toc")),
                    "ol" if inside && !ncx => deep = deep.saturating_add(1),
                    "a" if inside && !ncx => {
                        to = of.get("href").cloned();
                        words.clear();
                    }
                    "text" | "navLabel" => words.clear(),
                    _ => {}
                }
            }
            Ok(Event::Empty(tag)) => {
                let (tag, of) = read(&tag);
                if let ("content", Some(src)) = (tag.as_str(), of.get("src")) {
                    if !aside {
                        place(&words, src, deep);
                    }
                    words.clear();
                }
            }
            Ok(Event::Text(t)) => words.push_str(&t.decode().unwrap_or_default()),
            Ok(Event::GeneralRef(r)) => {
                words.push_str(&unescaped(&format!("&{};", String::from_utf8_lossy(&r))))
            }
            Ok(Event::End(tag)) => match tag.local_name().as_ref() {
                b"navPoint" => deep = deep.saturating_sub(1),
                b"pageList" | b"navList" => aside = false,
                b"ol" if inside && !ncx => deep = deep.saturating_sub(1),
                b"nav" => inside = false,
                b"a" if inside => {
                    if let Some(to) = to.take() {
                        place(&words, &to, deep);
                    }
                    words.clear();
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => return found,
            Ok(_) => {}
        }
    }
}

/// An address in one file of a book, as the name of another: `../img/a%20b.png` in `text/one.xhtml` is `img/a b.png`.
/// An anchor stays on it.
pub(crate) fn within(from: &str, address: &str) -> String {
    let (path, anchor) = address
        .split_once('#')
        .map_or((address, None), |(p, a)| (p, Some(a)));
    let mut parts: Vec<String> = match path.strip_prefix('/') {
        _ if path.is_empty() => from.split('/').map(str::to_owned).collect(),
        Some(_) => Vec::new(),
        None => from.rsplit_once('/').map_or(Vec::new(), |(dir, _)| {
            dir.split('/').map(str::to_owned).collect()
        }),
    };
    for part in unquoted(path).split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part.to_owned()),
        }
    }
    let name = parts.join("/");
    anchor.map_or(name.clone(), |a| format!("{name}#{}", unquoted(a)))
}

/// `%20` and its like.
fn unquoted(address: &str) -> String {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = (bytes[i] == b'%')
            .then(|| address.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Words out of a description that has markup written into it.
pub(crate) fn plain(said: &str) -> String {
    if !said.contains('<') {
        return said.to_owned();
    }
    let text =
        dom_query::Document::fragment(said.replace("<br", " <br").replace("</p>", "</p> ")).text();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
