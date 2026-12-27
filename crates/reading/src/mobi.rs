//! MOBI and AZW3: a Palm database (numbered records) with a book in it, in one of two shapes.
//!
//! - The older one (MOBI 6) is a single web page. Links are byte positions in it, pictures are numbers.
//! - The newer one (KF8, `.azw3`) is an EPUB taken apart: page skeletons, the fragments that go in them, style sheets
//!   and pictures. A `.mobi` often holds both, the newer after a record that says `BOUNDARY`; the newer is read.
//!
//! A book bought with DRM says so in its header, and is refused before anything else is read (ADR-0044).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::archive::whole;
use crate::epub::plain;
use crate::error::{PageError, Refusal};
use crate::info::{Direction, Info, Role};
use crate::words::{Bound, Page, Pictures, Place};

const MOST: u64 = 1 << 30;
/// No book of words is larger, unpacked.
const MOST_TEXT: usize = 128 << 20;

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?).into())
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// The database: where each record begins.
pub struct Mobi {
    bytes: Vec<u8>,
    records: Vec<usize>,
    /// Records that are pictures (and fonts, and other things), in the order the book numbers them, from 1.
    resources: Vec<usize>,
}

impl Mobi {
    fn record(&self, n: usize) -> Option<&[u8]> {
        let start = *self.records.get(n)?;
        let end = self.records.get(n + 1).copied().unwrap_or(self.bytes.len());
        self.bytes.get(start..end.max(start))
    }

    /// `picture/12`.
    fn numbered(&self, name: &str) -> Option<&[u8]> {
        let n: usize = name.strip_prefix("picture/")?.parse().ok()?;
        self.record(*self.resources.get(n.checked_sub(1)?)?)
    }
}

impl Pictures for Mobi {
    fn read(&self, name: &str) -> Result<Vec<u8>, PageError> {
        self.numbered(name)
            .map(<[u8]>::to_vec)
            .ok_or(PageError::None)
    }

    fn head(&self, name: &str, most: u64) -> Option<Vec<u8>> {
        self.numbered(name)
            .map(|b| b[..b.len().min(most as usize)].to_vec())
    }
}

/// What the first record of a book says. Its record numbers count from itself.
struct Header<'a> {
    at: usize,
    raw: &'a [u8],
    compression: usize,
    text_records: usize,
    utf8: bool,
    version: usize,
    /// Bits saying what is stuck on the end of every text record.
    tails: usize,
    exth: BTreeMap<usize, Vec<Vec<u8>>>,
}

impl<'a> Header<'a> {
    fn read(db: &'a Mobi, at: usize) -> Result<Self, Refusal> {
        let raw = db.record(at).ok_or(Refusal::Damaged)?;
        let n = |at| u32_at(raw, at).ok_or(Refusal::Damaged);
        match u16_at(raw, 12).ok_or(Refusal::Damaged)? {
            0 => {}
            1 => return Err(Refusal::Drm("Mobipocket")),
            _ => return Err(Refusal::Drm("Amazon Kindle")),
        }
        let mobi = raw.get(16..20) == Some(b"MOBI");
        let length = if mobi { n(20)? } else { 0 };
        let mut exth = BTreeMap::new();
        if mobi && n(128).is_ok_and(|flags| flags & 0x40 != 0) {
            exth = extras(raw.get(16 + length..).unwrap_or(&[]));
        }
        Ok(Self {
            at,
            raw,
            compression: u16_at(raw, 0).unwrap_or(1),
            text_records: u16_at(raw, 8).unwrap_or(0),
            utf8: mobi && n(28)? == 65001,
            version: if mobi { n(36)? } else { 1 },
            tails: if length >= 228 {
                u16_at(raw, 242).unwrap_or(0)
            } else {
                0
            },
            exth,
        })
    }

    /// A record number the header gives, in the whole file. All ones means there is none.
    fn index(&self, at: usize) -> Option<usize> {
        u32_at(self.raw, at)
            .filter(|n| *n != 0xffff_ffff && *n != 0)
            .map(|n| self.at + n)
    }

    fn said(&self, kind: usize) -> Option<String> {
        self.exth
            .get(&kind)
            .and_then(|v| v.first())
            .map(|b| self.text(b))
            .filter(|s| !s.trim().is_empty())
    }

    fn text(&self, bytes: &[u8]) -> String {
        if self.utf8 {
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(bytes)
                .0
                .into_owned()
        }
    }
}

fn extras(b: &[u8]) -> BTreeMap<usize, Vec<Vec<u8>>> {
    let mut found: BTreeMap<usize, Vec<Vec<u8>>> = BTreeMap::new();
    if !b.starts_with(b"EXTH") {
        return found;
    }
    let mut at = 12;
    for _ in 0..u32_at(b, 8).unwrap_or(0).min(1000) {
        let (Some(kind), Some(size)) = (u32_at(b, at), u32_at(b, at + 4)) else {
            break;
        };
        let Some(data) = size.checked_sub(8).and_then(|n| b.get(at + 8..at + 8 + n)) else {
            break;
        };
        found.entry(kind).or_default().push(data.to_vec());
        at += size;
    }
    found
}

pub fn open(path: &Path) -> Result<(Bound, Mobi), Refusal> {
    read(whole(path, MOST)?)
}

fn read(bytes: Vec<u8>) -> Result<(Bound, Mobi), Refusal> {
    let count = u16_at(&bytes, 76).ok_or(Refusal::Damaged)?;
    let records = (0..count)
        .map_while(|i| u32_at(&bytes, 78 + i * 8))
        .collect();
    let mut db = Mobi {
        bytes,
        records,
        resources: Vec::new(),
    };
    let first = Header::read(&db, 0)?;
    // The newer book, when the file holds both.
    let newer = first
        .exth
        .get(&121)
        .and_then(|v| u32_at(v.first()?, 0))
        .filter(|n| *n != 0xffff_ffff && *n > 0);
    let newer = newer.filter(|n| db.record(n - 1).is_some_and(|b| b.starts_with(b"BOUNDARY")));
    let header = match newer {
        Some(at) => Header::read(&db, at)?,
        None => first,
    };
    let old = Header::read(&db, 0)?;
    let from = u32_at(old.raw, 108)
        .filter(|n| *n != 0xffff_ffff)
        .unwrap_or(count);
    let mut resources: Vec<usize> = (from..newer.map_or(count, |n| n - 1)).collect();
    if let Some(at) = newer {
        resources.extend(
            u32_at(header.raw, 108)
                .filter(|n| *n != 0xffff_ffff)
                .map_or(count, |n| at + n)..count,
        );
    }
    let text = text(&db, &header)?;
    let mut bound = if header.version == 8 {
        newer_book(&db, &header, &text)?
    } else {
        older_book(&db, &header, &text)
    };
    bound.info = info(&header);
    bound.fixed = header.said(122).is_some_and(|f| f == "true");
    bound.cover = header
        .exth
        .get(&201)
        .and_then(|v| u32_at(v.first()?, 0))
        .filter(|n| *n != 0xffff_ffff)
        .map(|n| format!("picture/{}", n + 1));
    db.resources = resources;
    if bound.pages.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok((bound, db))
}

fn info(h: &Header) -> Info {
    let full = u32_at(h.raw, 84)
        .zip(u32_at(h.raw, 88))
        .and_then(|(at, n)| h.raw.get(at..at.checked_add(n)?))
        .map(|b| h.text(b));
    let rtl =
        h.said(525).is_some_and(|m| m.ends_with("-rl")) || h.said(527).is_some_and(|d| d == "rtl");
    let every = |kind| {
        h.exth
            .get(&kind)
            .into_iter()
            .flatten()
            .map(|b| h.text(b).trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    Info {
        title: h.said(503).or(full).filter(|t| !t.trim().is_empty()),
        summary: h.said(103).map(|s| plain(&s)),
        publisher: h.said(101),
        year: h
            .said(106)
            .and_then(|d| d.get(..4)?.parse().ok())
            .filter(|y| (1400..2200).contains(y)),
        people: every(100).map(|name| (Role::Writer, name)).collect(),
        genres: every(105).collect(),
        language: h
            .said(524)
            .map(|l| l.chars().take(2).collect::<String>().to_ascii_lowercase()),
        direction: rtl.then_some(Direction::RightToLeft),
        ..Info::default()
    }
}

// --------------------------------------------------------------------------------------------------------- the text

fn text(db: &Mobi, h: &Header) -> Result<Vec<u8>, Refusal> {
    let mut huff = match h.compression {
        1 | 2 => None,
        17480 => Some(Huff::read(db, h).ok_or(Refusal::Damaged)?),
        _ => return Err(Refusal::Damaged),
    };
    let mut out = Vec::new();
    for n in 1..=h.text_records {
        let Some(record) = db.record(h.at + n) else {
            break;
        };
        let record = &record[..record.len() - tail(record, h.tails)];
        match (&mut huff, h.compression) {
            (Some(huff), _) => huff.unpack(record, &mut out, 0),
            (None, 2) => unpack(record, &mut out),
            _ => out.extend_from_slice(record),
        }
        if out.len() > MOST_TEXT {
            return Err(Refusal::TooLarge);
        }
    }
    if out.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(out)
}

/// What is stuck on the end of a text record: for each bit but the first, a run that says its own length backwards;
/// for the first, the rest of a letter that was cut between two records.
fn tail(record: &[u8], flags: usize) -> usize {
    let mut cut = 0;
    for bit in (1..16).rev() {
        if flags & (1 << bit) != 0 {
            let left = &record[..record.len() - cut];
            let mut size = 0;
            for b in &left[left.len().saturating_sub(4)..] {
                if b & 0x80 != 0 {
                    size = 0;
                }
                size = (size << 7) | usize::from(b & 0x7f);
            }
            cut = (cut + size).min(record.len());
        }
    }
    if flags & 1 != 0 {
        if let Some(b) = record
            .len()
            .checked_sub(cut + 1)
            .and_then(|at| record.get(at))
        {
            cut += usize::from(b & 3) + 1;
        }
    }
    cut.min(record.len())
}

/// PalmDOC: letters, runs copied from up to 2,047 bytes back, and a space with a letter in one byte.
fn unpack(record: &[u8], out: &mut Vec<u8>) {
    let floor = out.len();
    let mut i = 0;
    while let Some(&c) = record.get(i) {
        i += 1;
        match c {
            1..=8 => {
                let end = (i + usize::from(c)).min(record.len());
                out.extend_from_slice(&record[i..end]);
                i = end;
            }
            0x80..=0xbf => {
                let Some(&next) = record.get(i) else { break };
                i += 1;
                let pair = usize::from(c) << 8 | usize::from(next);
                let (back, many) = ((pair >> 3) & 0x7ff, (pair & 7) + 3);
                for _ in 0..many {
                    let Some(&b) = out
                        .len()
                        .checked_sub(back)
                        .filter(|at| back > 0 && *at >= floor)
                        .and_then(|at| out.get(at))
                    else {
                        break;
                    };
                    out.push(b);
                }
            }
            0xc0..=0xff => out.extend([b' ', c ^ 0x80]),
            c => out.push(c),
        }
    }
}

/// The denser packing: codes of 1 to 32 bits that stand for phrases, which can themselves be packed.
struct Huff {
    /// By a code's first eight bits: its length, whether that is certain, and the highest code of that length.
    first: Vec<(u32, bool, u32)>,
    least: [u32; 33],
    most: [u32; 33],
    phrases: Vec<(Vec<u8>, bool)>,
}

impl Huff {
    fn read(db: &Mobi, h: &Header) -> Option<Self> {
        let (at, count) = (h.index(112)?, u32_at(h.raw, 116)?);
        let huff = db.record(at)?;
        if !huff.starts_with(b"HUFF") {
            return None;
        }
        let (first_at, ranges_at) = (u32_at(huff, 8)?, u32_at(huff, 12)?);
        let highest =
            |code: u32, bits: u32| (((u64::from(code) + 1) << (32 - bits)).wrapping_sub(1)) as u32;
        let first = (0..256)
            .map(|i| {
                let v = u32_at(huff, first_at + i * 4)? as u32;
                let bits = (v & 0x1f).max(1);
                Some((bits, v & 0x80 != 0, highest(v >> 8, bits)))
            })
            .collect::<Option<Vec<_>>>()?;
        let (mut least, mut most) = ([0; 33], [u32::MAX; 33]);
        for bits in 1..=32u32 {
            let at = ranges_at + (bits as usize - 1) * 8;
            least[bits as usize] = ((u32_at(huff, at)? as u64) << (32 - bits)) as u32;
            most[bits as usize] = highest(u32_at(huff, at + 4)? as u32, bits);
        }
        let mut phrases = Vec::new();
        for n in 1..count {
            let cdic = db.record(at + n)?;
            if !cdic.starts_with(b"CDIC") {
                return None;
            }
            let (all, bits) = (u32_at(cdic, 8)?, u32_at(cdic, 12)?);
            for i in 0..(1usize << bits.min(16)).min(all.saturating_sub(phrases.len())) {
                let at = 16 + u16_at(cdic, 16 + i * 2)?;
                let size = u16_at(cdic, at)?;
                phrases.push((
                    cdic.get(at + 2..at + 2 + (size & 0x7fff))?.to_vec(),
                    size & 0x8000 != 0,
                ));
            }
        }
        Some(Self {
            first,
            least,
            most,
            phrases,
        })
    }

    fn unpack(&mut self, record: &[u8], out: &mut Vec<u8>, deep: u8) {
        let bits = record.len() * 8;
        let mut at = 0;
        // The next 32 bits from any bit, zeros past the end.
        let window = |at: usize| {
            let mut eight = [0u8; 8];
            let from = at / 8;
            let have = record.len().saturating_sub(from).min(8);
            eight[..have].copy_from_slice(&record[from..from + have]);
            ((u64::from_be_bytes(eight) << (at % 8)) >> 32) as u32
        };
        while at < bits && out.len() <= MOST_TEXT {
            let code = window(at);
            let (mut size, sure, mut most) = self.first[(code >> 24) as usize];
            if !sure {
                while size < 32 && code < self.least[size as usize] {
                    size += 1;
                }
                most = self.most[size as usize];
            }
            at += size as usize;
            if at > bits {
                break;
            }
            let n = (u64::from(most.wrapping_sub(code)) >> (32 - size)) as usize;
            let Some((phrase, plain)) = self.phrases.get(n).cloned() else {
                break;
            };
            if plain {
                out.extend(phrase);
            } else if deep < 20 {
                let mut whole = Vec::new();
                self.unpack(&phrase, &mut whole, deep + 1);
                out.extend_from_slice(&whole);
                self.phrases[n] = (whole, true);
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------- the index records

type Tags = HashMap<u8, Vec<usize>>;

/// A number written in as many bytes as it needs, the last with its high bit set.
fn varied(b: &[u8], at: &mut usize) -> Option<usize> {
    let mut n = 0usize;
    for _ in 0..5 {
        let byte = *b.get(*at)?;
        *at += 1;
        n = (n << 7) | usize::from(byte & 0x7f);
        if byte & 0x80 != 0 {
            break;
        }
    }
    Some(n)
}

/// An index: its entries by name, and the words they point to.
struct Index {
    entries: Vec<(Vec<u8>, Tags)>,
    words: HashMap<usize, Vec<u8>>,
}

fn index(db: &Mobi, at: usize) -> Option<Index> {
    let head = db.record(at).filter(|b| b.starts_with(b"INDX"))?;
    let (tagx, count, word_records) = (u32_at(head, 4)?, u32_at(head, 24)?, u32_at(head, 52)?);
    let table = head.get(tagx..).filter(|b| b.starts_with(b"TAGX"))?;
    let (table_end, control) = (u32_at(table, 4)?, u32_at(table, 8)?);
    let tags: Vec<[u8; 4]> = table
        .get(12..table_end)?
        .chunks_exact(4)
        .map(|t| [t[0], t[1], t[2], t[3]])
        .collect();
    let mut found = Index {
        entries: Vec::new(),
        words: HashMap::new(),
    };
    for n in 1..=count.min(10_000) {
        let record = db.record(at + n).filter(|b| b.starts_with(b"INDX"))?;
        let (places, many) = (u32_at(record, 20)?, u32_at(record, 24)?);
        for i in 0..many.min(100_000) {
            let start = u16_at(record, places + 4 + i * 2)?;
            let size = usize::from(*record.get(start)?);
            let name = record.get(start + 1..start + 1 + size)?.to_vec();
            found
                .entries
                .push((name, entry(record, start + 1 + size, control, &tags)?));
        }
    }
    for n in 0..word_records.min(1000) {
        let Some(record) = db.record(at + count + 1 + n) else {
            break;
        };
        let mut i = 0;
        while record.get(i).is_some_and(|b| *b != 0) {
            let place = i;
            let Some(word) = varied(record, &mut i).and_then(|size| record.get(i..i + size)) else {
                break;
            };
            i += word.len();
            found.words.insert(n * 0x1_0000 + place, word.to_vec());
        }
    }
    Some(found)
}

/// One entry's tags: which of them it has is said by the bits of its control bytes.
fn entry(record: &[u8], start: usize, control: usize, table: &[[u8; 4]]) -> Option<Tags> {
    enum Many {
        Times(usize),
        Bytes(usize),
    }
    let mut at = start + control;
    let mut byte = 0;
    let mut has = Vec::new();
    for [tag, each, mask, end] in table.iter().copied() {
        if end == 1 {
            byte += 1;
            continue;
        }
        let value = *record.get(start + byte)? & mask;
        if value == 0 || mask == 0 {
            continue;
        }
        let many = if value == mask && mask.count_ones() > 1 {
            Many::Bytes(varied(record, &mut at)?)
        } else {
            Many::Times(usize::from(value >> mask.trailing_zeros()))
        };
        has.push((tag, usize::from(each), many));
    }
    let mut tags = Tags::new();
    for (tag, each, many) in has {
        let values = tags.entry(tag).or_default();
        match many {
            Many::Times(times) => {
                for _ in 0..times * each {
                    values.push(varied(record, &mut at)?);
                }
            }
            Many::Bytes(bytes) => {
                let end = at + bytes;
                while at < end {
                    values.push(varied(record, &mut at)?);
                }
            }
        }
    }
    Some(tags)
}

// ----------------------------------------------------------------------------------------------- MOBI 6: one web page

fn older_book(db: &Mobi, h: &Header, text: &[u8]) -> Bound {
    let mut contents: Vec<(String, usize, u8)> = Vec::new();
    if let Some(ncx) = h.index(244).and_then(|at| index(db, at)) {
        for (_, tags) in &ncx.entries {
            let of = |tag: u8| tags.get(&tag).and_then(|v| v.first()).copied();
            if let (Some(at), Some(word)) = (of(1), of(3).and_then(|w| ncx.words.get(&w))) {
                contents.push((h.text(word), at, of(4).unwrap_or(0) as u8));
            }
        }
    }
    // Where links and the contents lead, each to be given an anchor.
    let mut wanted: Vec<usize> = filepos(text)
        .chain(contents.iter().map(|c| c.1))
        .filter(|at| *at < text.len())
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    // Pages end where the book says so.
    let mut cuts = vec![0];
    cuts.extend(found(text, b"<mbp:pagebreak"));
    cuts.push(text.len());
    let mut pages = Vec::new();
    let mut page_of: BTreeMap<usize, usize> = BTreeMap::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let here = wanted.iter().copied().filter(|at| (from..to).contains(at));
        let html = with_anchors(
            &text[from..to],
            here.map(|at| (at - from, format!("at{at}"))),
        );
        if html.is_empty() {
            continue;
        }
        page_of.insert(from, pages.len());
        pages.push(Page {
            name: format!("page{}", pages.len()),
            html: h.text(&html),
        });
    }
    let whereabouts = |at: usize| {
        page_of
            .range(..=at)
            .next_back()
            .map_or(String::new(), |(_, n)| format!("page{n}#at{at}"))
    };
    for page in &mut pages {
        page.html = rewritten(&page.html, |attribute, value| match attribute {
            "filepos" => Some(("href", whereabouts(value.parse().ok()?))),
            "recindex" => Some(("src", format!("picture/{}", value.parse::<usize>().ok()?))),
            _ => None,
        });
    }
    let contents = contents
        .into_iter()
        .map(|(title, at, deep)| Place {
            title,
            to: whereabouts(at),
            deep,
        })
        .collect();
    Bound {
        pages,
        contents,
        ..Bound::default()
    }
}

/// Every place `what` stands in the text, small letters or not.
fn found<'a>(text: &'a [u8], what: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    text.windows(what.len())
        .enumerate()
        .filter(move |(_, w)| w.eq_ignore_ascii_case(what))
        .map(|(at, _)| at)
}

fn filepos(text: &[u8]) -> impl Iterator<Item = usize> + '_ {
    found(text, b"filepos=").filter_map(|at| {
        let rest = &text[at + 8..];
        let digits: String = rest
            .iter()
            .skip_while(|b| **b == b'"' || **b == b'\'')
            .take_while(|b| b.is_ascii_digit())
            .map(|b| char::from(*b))
            .collect();
        digits.parse().ok()
    })
}

/// Put anchors into a page at these bytes, in order. One inside a tag goes before it.
fn with_anchors(html: &[u8], anchors: impl Iterator<Item = (usize, String)>) -> Vec<u8> {
    let mut out = Vec::with_capacity(html.len() + 256);
    let mut done = 0;
    for (at, name) in anchors {
        let mut at = at.min(html.len());
        let before = &html[..at];
        let open = before.iter().rposition(|b| *b == b'<');
        if open > before.iter().rposition(|b| *b == b'>') {
            at = open.unwrap_or(at);
        }
        // Nor inside a letter of several bytes.
        while at < html.len() && at > 0 && html[at] & 0xc0 == 0x80 {
            at -= 1;
        }
        let at = at.max(done);
        out.extend_from_slice(&html[done..at]);
        out.extend_from_slice(format!(r#"<a id="{name}"></a>"#).as_bytes());
        done = at;
    }
    out.extend_from_slice(&html[done..]);
    out
}

/// Attributes of the book's own kind as the ones a web page has: `recindex="00012"` as `src="picture/12"`.
fn rewritten(html: &str, of: impl Fn(&str, &str) -> Option<(&'static str, String)>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = ["filepos=", "recindex="]
        .iter()
        .filter_map(|a| rest.find(a))
        .min()
    {
        let name = if rest[at..].starts_with("filepos") {
            "filepos"
        } else {
            "recindex"
        };
        out.push_str(&rest[..at]);
        let from = &rest[at + name.len() + 1..];
        let quoted = from.trim_start_matches(['"', '\'']);
        let end = quoted
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(quoted.len());
        match of(name, &quoted[..end]) {
            Some((as_name, value)) => {
                out.push_str(&format!(r#"{as_name}="{value}""#));
                rest = quoted[end..].trim_start_matches(['"', '\'']);
            }
            None => {
                out.push_str(&rest[at..at + name.len()]);
                rest = &rest[at + name.len()..];
            }
        }
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------------------------------- KF8: an EPUB taken apart

struct Fragment {
    /// Where it goes, in the text as it is once all is put together.
    at: usize,
    size: usize,
}

fn newer_book(db: &Mobi, h: &Header, text: &[u8]) -> Result<Bound, Refusal> {
    // The text is several files on end: the pages, then style sheets and drawings.
    let mut flows: Vec<&[u8]> = Vec::new();
    if let Some(fdst) = h
        .index(192)
        .and_then(|at| db.record(at))
        .filter(|b| b.starts_with(b"FDST"))
    {
        for i in 0..u32_at(fdst, 8).unwrap_or(0).min(10_000) {
            let (Some(from), Some(to)) = (u32_at(fdst, 12 + i * 8), u32_at(fdst, 16 + i * 8))
            else {
                break;
            };
            flows.push(text.get(from..to.min(text.len()).max(from)).unwrap_or(&[]));
        }
    }
    let pages_text = flows
        .first()
        .copied()
        .filter(|f| !f.is_empty())
        .unwrap_or(text);
    let skeletons = h
        .index(252)
        .and_then(|at| index(db, at))
        .ok_or(Refusal::Damaged)?;
    let fragments: Vec<Fragment> = h
        .index(248)
        .and_then(|at| index(db, at))
        .map(|i| i.entries)
        .unwrap_or_default()
        .iter()
        .map(|(name, tags)| Fragment {
            at: String::from_utf8_lossy(name).trim().parse().unwrap_or(0),
            size: tags.get(&6).and_then(|v| v.get(1)).copied().unwrap_or(0),
        })
        .collect();

    // Put the pages together. `starts` is where each begins in the whole.
    let (mut raw, mut starts, mut next) = (Vec::new(), Vec::new(), 0);
    for (_, tags) in &skeletons.entries {
        let place = |i: usize| tags.get(&6).and_then(|v| v.get(i)).copied();
        let (Some(at), Some(size)) = (place(0), place(1)) else {
            continue;
        };
        let count = tags.get(&1).and_then(|v| v.first()).copied().unwrap_or(0);
        let mut page = pages_text
            .get(at..at.saturating_add(size))
            .unwrap_or(&[])
            .to_vec();
        let mut from = at + size;
        for _ in 0..count {
            let Some(f) = fragments.get(next) else { break };
            let piece = pages_text
                .get(from..from.saturating_add(f.size))
                .unwrap_or(&[]);
            let into = f.at.saturating_sub(at).min(page.len());
            page.splice(into..into, piece.iter().copied());
            from += f.size;
            next += 1;
        }
        starts.push(at);
        raw.push(page);
    }
    let page_at = |at: usize| starts.partition_point(|s| *s <= at).checked_sub(1);

    let ncx = h.index(244).and_then(|at| index(db, at));
    let mut contents: Vec<(String, usize, u8)> = Vec::new();
    for (_, tags) in ncx.iter().flat_map(|i| &i.entries) {
        let of = |tag: u8, i: usize| tags.get(&tag).and_then(|v| v.get(i)).copied();
        let at = match (of(6, 0), of(6, 1)) {
            (Some(f), Some(off)) => fragments.get(f).map(|f| f.at + off),
            _ => of(1, 0),
        };
        if let (Some(at), Some(word)) = (at, of(3, 0).and_then(|w| ncx.as_ref()?.words.get(&w))) {
            contents.push((h.text(word), at, of(4, 0).unwrap_or(0) as u8));
        }
    }
    let mut wanted: Vec<usize> = contents.iter().map(|c| c.1).collect();
    let linked = |value: &str| {
        // `kindle:pos:fid:0001:off:0000000000`, both numbers in base 32.
        let mut parts = value.strip_prefix("kindle:pos:fid:")?.split(':');
        let (f, off) = (
            base32(parts.next()?)?,
            parts.nth(1).and_then(base32).unwrap_or(0),
        );
        Some(fragments.get(f)?.at + off)
    };
    let html: Vec<String> = raw.iter().map(|p| h.text(p)).collect();
    for page in &html {
        wanted.extend(kindle(page).filter_map(linked));
    }
    wanted.sort_unstable();
    wanted.dedup();

    let whereabouts = |at: usize| page_at(at).map_or(String::new(), |n| format!("page{n}#at{at}"));
    let drawing = |n: usize| -> Option<String> {
        // A drawing that only holds a picture: the cover, most often.
        let svg = h.text(flows.get(n)?);
        let held =
            kindle(&svg).find_map(|v| base32(v.strip_prefix("kindle:embed:")?.split('?').next()?));
        held.map(|n| format!("picture/{n}"))
    };
    let mut pages = Vec::new();
    for (n, page) in raw.iter().enumerate() {
        let until = starts.get(n + 1).copied().unwrap_or(usize::MAX);
        let here = wanted
            .iter()
            .copied()
            .filter(|at| (starts[n]..until).contains(at));
        let page = with_anchors(page, here.map(|at| (at - starts[n], format!("at{at}"))));
        let page = h.text(&page);
        let mut out = String::with_capacity(page.len());
        let mut rest = page.as_str();
        while let Some(at) = rest.find("kindle:") {
            out.push_str(&rest[..at]);
            let end = rest[at..]
                .find(['"', '\'', ' ', '>', ')'])
                .map_or(rest.len(), |e| at + e);
            let value = &rest[at..end];
            if let Some(at) = linked(value) {
                out.push_str(&whereabouts(at));
            } else if let Some(n) = value
                .strip_prefix("kindle:embed:")
                .and_then(|v| base32(v.split('?').next()?))
            {
                out.push_str(&format!("picture/{n}"));
            } else if let Some(name) = value
                .strip_prefix("kindle:flow:")
                .and_then(|v| drawing(base32(v.split('?').next()?)?))
            {
                out.push_str(&name);
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        pages.push(Page {
            name: format!("page{n}"),
            html: out,
        });
    }
    let sheets = flows
        .iter()
        .skip(1)
        .filter(|f| !f.trim_ascii_start().starts_with(b"<"))
        .map(|f| h.text(f))
        .collect();
    let contents = contents
        .into_iter()
        .map(|(title, at, deep)| Place {
            title,
            to: whereabouts(at),
            deep,
        })
        .collect();
    Ok(Bound {
        pages,
        sheets,
        contents,
        ..Bound::default()
    })
}

/// The book's own addresses in a page.
fn kindle(page: &str) -> impl Iterator<Item = &str> {
    page.match_indices("kindle:").map(|(at, _)| {
        let rest = &page[at..];
        &rest[..rest.find(['"', '\'', ' ', '>', ')']).unwrap_or(rest.len())]
    })
}

fn base32(digits: &str) -> Option<usize> {
    (!digits.is_empty()).then_some(())?;
    digits.chars().try_fold(0usize, |n, c| {
        n.checked_mul(32)?.checked_add(c.to_digit(32)? as usize)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_runs_and_spaces_unpack() {
        let mut out = Vec::new();
        // "the cat" + a run of 4 from 7 back + 3 letters as they are + a space with "A".
        unpack(b"the cat\x80\x39\x03\xe2\x80\x94\xc1", &mut out);
        assert_eq!(out, "the catthe \u{2014} A".as_bytes());
        // What points before the beginning gives nothing, and does not read past it.
        let mut out = Vec::new();
        unpack(b"a\xbf\xff\x80", &mut out);
        assert_eq!(out, b"a");
    }

    #[test]
    fn what_is_stuck_on_a_record_is_taken_off() {
        assert_eq!(tail(b"text", 0), 0);
        // Two bytes of a letter that went over the end, and their count.
        assert_eq!(tail(b"text\xe2\x80\x02", 1), 3);
        // A run of three bytes that says so.
        assert_eq!(tail(b"textab\x83", 2), 3);
        assert_eq!(tail(b"text\x02ab\x83", 3), 6);
        assert_eq!(tail(b"", 3), 0);
        assert_eq!(tail(b"\xff\xff\xff\xff", 0xffff), 4);
    }

    #[test]
    fn numbers_as_a_book_writes_them() {
        assert_eq!(base32("0001"), Some(1));
        assert_eq!(base32("00V"), Some(31));
        assert_eq!(base32("0010"), Some(32));
        assert_eq!(base32(""), None);
        assert_eq!(base32("Z"), None);
        let mut at = 0;
        assert_eq!(varied(&[0x01, 0x82], &mut at), Some(130));
        assert_eq!(varied(&[0x01], &mut 0), None);
    }

    #[test]
    fn an_anchor_goes_before_the_tag_it_points_into() {
        let put = |at| {
            String::from_utf8(with_anchors(
                "<p class=\"x\">né</p>".as_bytes(),
                [(at, "a".to_owned())].into_iter(),
            ))
            .unwrap()
        };
        assert_eq!(put(4), "<a id=\"a\"></a><p class=\"x\">né</p>");
        assert_eq!(put(13), "<p class=\"x\"><a id=\"a\"></a>né</p>");
        assert_eq!(put(15), "<p class=\"x\">n<a id=\"a\"></a>é</p>");
        assert_eq!(put(900), "<p class=\"x\">né</p><a id=\"a\"></a>");
    }
}
