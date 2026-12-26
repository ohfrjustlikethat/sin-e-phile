//! Books of every kind, made here: no file of anybody's is in the repository.
#![allow(dead_code)]

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

pub type Made = Vec<(String, Vec<u8>)>;

/// A page `n` of a comic, told from the others by its width.
pub fn page(n: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let picture = image::RgbImage::from_fn(40 + n, 60, |x, y| {
        image::Rgb([(x * 5) as u8, (y * 4) as u8, n as u8 * 9])
    });
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Twelve pages, out of order as archives have them, with what else is found beside them.
pub fn comic() -> Made {
    let mut files: Made = [10, 2, 1, 11, 3, 4, 5, 12, 6, 7, 8, 9]
        .map(|n| (format!("Some Comic 01/page {n}.png"), page(n)))
        .into();
    files.push(("__MACOSX/Some Comic 01/._page 1.png".into(), vec![0; 40]));
    files.push(("Some Comic 01/Thumbs.db".into(), vec![1; 90]));
    files.push((
        "ComicInfo.xml".into(),
        br#"<?xml version="1.0"?><ComicInfo><Series>Some Comic</Series><Number>1</Number><Title>The First</Title><Manga>YesAndRightToLeft</Manga><Writer>A Writer</Writer></ComicInfo>"#.to_vec(),
    ));
    files
}

pub fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn zip(files: &Made) -> Vec<u8> {
    zip_with(files, None)
}

pub fn zip_with(files: &Made, password: Option<&str>) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(name.as_str(), options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    let mut out = zip.finish().unwrap().into_inner();
    if password.is_some() {
        // The bit that says an entry is encrypted, in each of its two headers.
        for (mark, at) in [(b"PK\x03\x04", 6), (b"PK\x01\x02", 8)] {
            let places: Vec<usize> = out
                .windows(4)
                .enumerate()
                .filter(|(_, w)| *w == mark)
                .map(|(i, _)| i)
                .collect();
            for i in places {
                out[i + at] |= 1;
            }
        }
    }
    out
}

pub fn rar(
    files: &Made,
    format: rars::ArchiveVersion,
    solid: bool,
    password: Option<&str>,
    names_too: bool,
) -> Vec<u8> {
    let mut made = rars::Builder::new(format)
        .solid(solid)
        .password(password.map(|p| p.as_bytes().to_vec()))
        .header_encryption(names_too);
    for (name, bytes) in files {
        made.add_bytes(name.clone().into_bytes(), bytes.clone(), None, None)
            .unwrap();
    }
    let mut out = Vec::new();
    made.write_to(&mut out, &rars::WriterResources::default(), None)
        .unwrap();
    out
}

/// The first two parts of an archive cut into several.
pub fn rar_in_parts(files: &Made) -> [Vec<u8>; 2] {
    let mut made = rars::Builder::new(rars::ArchiveVersion::Rar50).volume_size(Some(1500));
    for (name, bytes) in files {
        made.add_bytes(name.clone().into_bytes(), bytes.clone(), None, None)
            .unwrap();
    }
    let mut parts = made.build_volumes(None).unwrap().into_iter();
    [parts.next().unwrap(), parts.next().unwrap()]
}

pub fn seven_zip(files: &Made, password: Option<&str>) -> Vec<u8> {
    let mut out = sevenz_rust2::ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    if let Some(p) = password {
        out.set_content_methods(vec![
            sevenz_rust2::encoder_options::AesEncoderOptions::new(p.into()).into(),
            sevenz_rust2::EncoderMethod::LZMA2.into(),
        ]);
        out.set_encrypt_header(false);
    }
    for (name, bytes) in files {
        out.push_archive_entry(
            sevenz_rust2::ArchiveEntry::new_file(name),
            Some(bytes.as_slice()),
        )
        .unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// A PDF of blank pages, each this wide and high in points.
pub fn pdf(sizes: &[(u32, u32)]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut places = Vec::new();
    let mut put = |out: &mut Vec<u8>, text: String| {
        places.push(out.len());
        out.extend(format!("{} 0 obj\n{text}\nendobj\n", places.len()).bytes());
    };
    put(&mut out, "<< /Type /Catalog /Pages 2 0 R >>".into());
    let kids: Vec<String> = (0..sizes.len()).map(|i| format!("{} 0 R", i + 3)).collect();
    put(
        &mut out,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            sizes.len()
        ),
    );
    for (w, h) in sizes {
        put(
            &mut out,
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] >>"),
        );
    }
    let start = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1).bytes());
    for at in &places {
        out.extend(format!("{at:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
            places.len() + 1
        )
        .bytes(),
    );
    out
}

pub const OPF: &str = r##"<?xml version="1.0"?>
<package xmlns="urn:opf" version="3.0">
 <metadata xmlns:dc="urn:dc">
  <dc:title>The Long Way &amp; Back</dc:title><dc:creator id="c1">Ada Writer</dc:creator><dc:creator id="c2">Bo Painter</dc:creator>
  <meta refines="#c1" property="role">aut</meta><meta refines="#c2" property="role">ill</meta>
  <dc:language>en-GB</dc:language><dc:date>1987-05-01</dc:date><dc:description>&lt;p&gt;Two &lt;i&gt;friends&lt;/i&gt;.&lt;/p&gt;</dc:description>
  <meta property="belongs-to-collection" id="s">The Ways</meta><meta refines="#s" property="group-position">2</meta>
  <meta name="cover" content="cov"/>
 </metadata>
 <manifest>
  <item id="cov" href="img/cover%20one.png" media-type="image/png"/><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
  <item id="css" href="book.css" media-type="text/css"/><item id="a" href="text/one.xhtml" media-type="application/xhtml+xml"/>
  <item id="b" href="text/two.xhtml" media-type="application/xhtml+xml"/>
 </manifest>
 <spine><itemref idref="a"/><itemref idref="b"/><itemref idref="nav" linear="no"/></spine>
</package>"##;

pub fn epub() -> Made {
    let file = |name: &str, text: &str| (name.to_owned(), text.as_bytes().to_vec());
    vec![
        file("mimetype", "application/epub+zip"),
        file(
            "META-INF/container.xml",
            r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        ),
        file("OEBPS/book.opf", OPF),
        file(
            "OEBPS/nav.xhtml",
            r#"<html xmlns:epub="urn:ops"><body><nav epub:type="toc"><ol><li><a href="text/one.xhtml">One</a><ol><li><a href="text/one.xhtml#later">Later <i>that</i> day</a></li></ol></li><li><a href="text/two.xhtml">Two</a></li></ol></nav><nav epub:type="page-list"><ol><li><a href="text/one.xhtml">1</a></li></ol></nav></body></html>"#,
        ),
        file("OEBPS/book.css", ".it { font-style: italic }"),
        file(
            "OEBPS/text/one.xhtml",
            r#"<html><head><title>x</title><script>alert(1)</script></head><body><h1>One</h1><p>They set <span class="it">out</span>.</p><p id="later" onclick="alert(2)">It rained. See <a href="two.xhtml#end">the end</a>, or <a href="https://books.example/">the shop</a>.</p><img src="../img/cover%20one.png" alt="A road"/></body></html>"#,
        ),
        file(
            "OEBPS/text/two.xhtml",
            r#"<html><body><h1>Two</h1><p id="end">Home.</p></body></html>"#,
        ),
        ("OEBPS/img/cover one.png".into(), page(7)),
    ]
}

/// The same with one of its files changed, or a file more.
pub fn with(mut files: Made, name: &str, bytes: &str) -> Made {
    files.retain(|(n, _)| n != name);
    files.push((name.into(), bytes.as_bytes().to_vec()));
    files
}

// ------------------------------------------------------------------------------------------------ MOBI and AZW3

fn varied(n: usize) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8 | 0x80];
    let mut n = n >> 7;
    while n > 0 {
        out.insert(0, (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

type Entries = Vec<(Vec<u8>, u8, Vec<usize>)>;

/// An index of one record of entries, and one of words. Each tag is `(number, values each, bit)`.
fn index(tags: &[(u8, u8, u8)], entries: &Entries, words: &[u8]) -> Vec<Vec<u8>> {
    let header = |count: usize, places: usize, all: usize, words: usize| {
        let mut h = vec![0; 192];
        h[..4].copy_from_slice(b"INDX");
        for (at, n) in [(4, 192), (20, places), (24, count), (36, all), (52, words)] {
            h[at..at + 4].copy_from_slice(&(n as u32).to_be_bytes());
        }
        h
    };
    let mut head = header(1, 0, entries.len(), usize::from(!words.is_empty()));
    head.extend(b"TAGX");
    head.extend((12 + 4 * (tags.len() as u32 + 1)).to_be_bytes());
    head.extend(1u32.to_be_bytes());
    for (tag, each, bit) in tags {
        head.extend([*tag, *each, *bit, 0]);
    }
    head.extend([0, 0, 0, 1]);
    let (mut body, mut places) = (Vec::new(), Vec::new());
    for (name, control, values) in entries {
        places.push(192 + body.len());
        body.push(name.len() as u8);
        body.extend(name);
        body.push(*control);
        values.iter().for_each(|v| body.extend(varied(*v)));
    }
    let mut data = header(entries.len(), 192 + body.len(), 0, 0);
    data.extend(body);
    data.extend(b"IDXT");
    places
        .iter()
        .for_each(|p| data.extend((*p as u16).to_be_bytes()));
    let mut records = vec![head, data];
    if !words.is_empty() {
        records.push(words.to_vec());
    }
    records
}

/// Words for an index, and where each is.
fn words(of: &[&str]) -> (Vec<u8>, Vec<usize>) {
    let mut out = Vec::new();
    let places = of
        .iter()
        .map(|w| {
            let at = out.len();
            out.extend(varied(w.len()));
            out.extend(w.as_bytes());
            at
        })
        .collect();
    (out, places)
}

fn database(records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0; 78];
    out[..9].copy_from_slice(b"Some Book");
    out[60..68].copy_from_slice(b"BOOKMOBI");
    out[76..78].copy_from_slice(&(records.len() as u16).to_be_bytes());
    let mut at = 78 + records.len() * 8 + 2;
    for (i, r) in records.iter().enumerate() {
        out.extend((at as u32).to_be_bytes());
        out.extend((i as u32).to_be_bytes());
        at += r.len();
    }
    out.extend([0, 0]);
    records.iter().for_each(|r| out.extend(r));
    out
}

struct Head {
    version: u32,
    compression: u16,
    texts: u16,
    encryption: u16,
    /// `(where, what)`: record numbers and the like.
    set: Vec<(usize, u32)>,
    exth: Vec<(u32, Vec<u8>)>,
}

fn head(h: &Head) -> Vec<u8> {
    let mut out = vec![0; 16 + 264];
    out[0..2].copy_from_slice(&h.compression.to_be_bytes());
    out[8..10].copy_from_slice(&h.texts.to_be_bytes());
    out[12..14].copy_from_slice(&h.encryption.to_be_bytes());
    out[16..20].copy_from_slice(b"MOBI");
    let mut set = vec![
        (20, 264),
        (28, 65001),
        (36, h.version),
        (128, 0x40),
        (192, u32::MAX),
        (244, u32::MAX),
        (248, u32::MAX),
        (252, u32::MAX),
    ];
    set.extend(&h.set);
    for (at, n) in set {
        out[at..at + 4].copy_from_slice(&n.to_be_bytes());
    }
    out.extend(b"EXTH");
    out.extend((12 + h.exth.iter().map(|(_, b)| 8 + b.len()).sum::<usize>() as u32).to_be_bytes());
    out.extend((h.exth.len() as u32).to_be_bytes());
    for (kind, bytes) in &h.exth {
        out.extend(kind.to_be_bytes());
        out.extend((8 + bytes.len() as u32).to_be_bytes());
        out.extend(bytes);
    }
    out
}

fn about() -> Vec<(u32, Vec<u8>)> {
    vec![
        (503, b"The Long Way".to_vec()),
        (100, b"Ada Writer".to_vec()),
        (106, b"1987-05-01".to_vec()),
        (524, b"en-gb".to_vec()),
        (201, 0u32.to_be_bytes().to_vec()),
    ]
}

/// How a book's text is packed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Packed {
    Not,
    /// PalmDOC: runs seen before, and a space with a letter in one byte.
    Palm,
    /// HUFF and CDIC: codes that stand for phrases.
    Huff,
}

fn palm(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let seen = (3..=10.min(text.len() - at)).rev().find_map(|n| {
            (1..=at.min(2047))
                .find(|back| (0..n).all(|i| text[at - back + i % back] == text[at + i]))
                .map(|back| (back, n))
        });
        if let Some((back, n)) = seen {
            out.extend((0x8000 | (back << 3 | (n - 3)) as u16).to_be_bytes());
            at += n;
        } else if text[at] == b' ' && text.get(at + 1).is_some_and(|c| (0x40..0x80).contains(c)) {
            out.push(text[at + 1] ^ 0x80);
            at += 2;
        } else if text[at] < 0x80 {
            out.push(text[at]);
            at += 1;
        } else {
            let n = text[at..]
                .iter()
                .take(8)
                .take_while(|c| **c >= 0x80)
                .count();
            out.push(n as u8);
            out.extend(&text[at..at + n]);
            at += n;
        }
    }
    out
}

/// The phrases of a book, the commonest first: two have codes of 2 bits, six of 4, and the rest of 12.
struct Phrases(Vec<Vec<u8>>);

impl Phrases {
    fn code(i: usize) -> (u32, u32) {
        match i {
            0..=1 => (3 - i as u32, 2),
            2..=7 => (7 - (i as u32 - 2), 4),
            _ => (0x1ff - (i as u32 - 8), 12),
        }
    }

    fn of(text: &[u8]) -> Self {
        let mut all: Vec<Vec<u8>> = ["<p>", "</p>", "e", " ", "t", "</", "<h1>", "They set "]
            .map(|s| s.as_bytes().to_vec())
            .to_vec();
        let mut letters: Vec<u8> = text.to_vec();
        letters.sort_unstable();
        letters.dedup();
        all.extend(
            letters
                .iter()
                .filter(|c| !b"e t".contains(c))
                .map(|c| vec![*c]),
        );
        Self(all)
    }

    fn pack(&self, text: &[u8], without: Option<usize>) -> Vec<u8> {
        let (mut out, mut held, mut bits, mut at) = (Vec::new(), 0u64, 0, 0);
        while at < text.len() {
            let i = (0..self.0.len())
                .filter(|i| Some(*i) != without && text[at..].starts_with(&self.0[*i]))
                .max_by_key(|i| self.0[*i].len())
                .unwrap();
            let (code, long) = Self::code(i);
            held = held << long | u64::from(code);
            bits += long;
            at += self.0[i].len();
            while bits >= 8 {
                bits -= 8;
                out.push((held >> bits) as u8);
            }
        }
        if bits > 0 {
            out.push((held << (8 - bits)) as u8);
        }
        out
    }

    /// The table of codes, and the phrases in records of 32. The last of the common ones is itself packed.
    fn records(&self) -> Vec<Vec<u8>> {
        let mut huff = b"HUFF".to_vec();
        for n in [24u32, 24, 24 + 1024, 0, 0] {
            huff.extend(n.to_be_bytes());
        }
        for byte in 0..256u32 {
            let (long, sure, most) = match byte {
                0x80.. => (2u32, 0x80u32, 3u32),
                0x20..=0x7f => (4, 0x80, 7 + 2),
                _ => (9, 0, 0),
            };
            huff.extend((most << 8 | sure | long).to_be_bytes());
        }
        for long in 1..=32u32 {
            let (least, most) = match long {
                2 => (2, 3),
                4 => (2, 7 + 2),
                5..=11 => (2 << (long - 4), 0),
                12 => (0x1ff - (self.0.len() as u32 - 9), 0x1ff + 8),
                _ => (0, 0),
            };
            huff.extend(u32::to_be_bytes(least));
            huff.extend(u32::to_be_bytes(most));
        }
        let mut records = vec![huff];
        for (n, some) in self.0.chunks(32).enumerate() {
            let mut cdic = b"CDIC".to_vec();
            for v in [16, self.0.len() as u32, 5] {
                cdic.extend(v.to_be_bytes());
            }
            let mut words = Vec::new();
            for (i, phrase) in some.iter().enumerate() {
                cdic.extend((some.len() as u16 * 2 + words.len() as u16).to_be_bytes());
                if n * 32 + i == 7 {
                    let packed = self.pack(phrase, Some(7));
                    words.extend((packed.len() as u16).to_be_bytes());
                    words.extend(packed);
                } else {
                    words.extend((phrase.len() as u16 | 0x8000).to_be_bytes());
                    words.extend(phrase);
                }
            }
            cdic.extend(words);
            records.push(cdic);
        }
        records
    }
}

/// The older kind: one page, links by where they lead in it, a picture by number.
pub fn mobi6(encryption: u16) -> Vec<u8> {
    mobi6_as(encryption, Packed::Not)
}

pub fn mobi6_as(encryption: u16, packed: Packed) -> Vec<u8> {
    let mut text = String::from(
        r#"<html><body><h1>One</h1><p>They set <i>out</i>. See <a filepos=0000000000>the end</a>.</p><img recindex="00001"><mbp:pagebreak/>"#,
    );
    let two = text.len();
    text.push_str("<h1>Two</h1><p>Home, to the caf\u{e9}, the caf\u{e9}.</p></body></html>");
    let text = text.replace("filepos=0000000000", &format!("filepos={two:010}"));
    let (names, at) = words(&["One", "Two"]);
    let entries = vec![
        (b"000".to_vec(), 7, vec![0, at[0], 0]),
        (b"001".to_vec(), 7, vec![two, at[1], 0]),
    ];
    let mut records = vec![Vec::new()];
    // In two records, cut in the middle of a word.
    let (a, b) = text.as_bytes().split_at(two / 2);
    let phrases = Phrases::of(text.as_bytes());
    for part in [a, b] {
        records.push(match packed {
            Packed::Not => part.to_vec(),
            Packed::Palm => palm(part),
            Packed::Huff => phrases.pack(part, None),
        });
    }
    let mut set = vec![(244, 3), (108, 6)];
    records.extend(index(&[(1, 1, 1), (3, 1, 2), (4, 1, 4)], &entries, &names));
    records.push(page(7));
    if packed != Packed::Not {
        // What Kindle sticks on the end of a record: nothing of a cut letter, and three bytes that say they are three.
        set.push((240, 0b11));
        records[1..3]
            .iter_mut()
            .for_each(|r| r.extend([0, b'x', b'y', 0x83]));
    }
    if packed == Packed::Huff {
        let more = phrases.records();
        set.extend([(112, records.len() as u32), (116, more.len() as u32)]);
        records.extend(more);
    }
    records[0] = head(&Head {
        version: 6,
        compression: match packed {
            Packed::Not => 1,
            Packed::Palm => 2,
            Packed::Huff => 17480,
        },
        texts: 2,
        encryption,
        set,
        exth: about(),
    });
    database(&records)
}

/// The newer kind: page skeletons, what goes in them, a style sheet and a picture.
pub fn azw3() -> Vec<u8> {
    let skeletons = [
        r#"<html><head></head><body class="x"></body></html>"#,
        "<html><head></head><body></body></html>",
    ];
    let pieces = [
        r#"<h1>One</h1><p>They set <span class="it">out</span>. See <a href="kindle:pos:fid:0001:off:0000000003">the end</a>.</p><img src="kindle:embed:0001?mime=image/png"/>"#,
        "<h1>Two</h1><p>Home.</p>",
    ];
    let (mut text, mut skel, mut frag, mut at) =
        (String::new(), Entries::new(), Entries::new(), Vec::new());
    for (i, (s, p)) in skeletons.iter().zip(pieces).enumerate() {
        let start = text.len();
        let into = start + s.find("</body>").unwrap();
        skel.push((
            format!("SKEL{i:010}").into_bytes(),
            5,
            vec![1, start, s.len()],
        ));
        frag.push((format!("{into:010}").into_bytes(), 8, vec![0, p.len()]));
        at.push(into);
        text.push_str(s);
        text.push_str(p);
    }
    let pages = text.len();
    text.push_str(".it { font-style: italic }");
    let (names, w) = words(&["One", "Two"]);
    let ncx = vec![
        (b"000".to_vec(), 7, vec![w[0], 0, 0, 0]),
        (b"001".to_vec(), 7, vec![w[1], 0, 1, 0]),
    ];
    let mut fdst = b"FDST".to_vec();
    for n in [12, 2, 0, pages, pages, text.len()] {
        fdst.extend((n as u32).to_be_bytes());
    }
    let mut records = vec![Vec::new(), text.into_bytes()];
    let mut put = |more: Vec<Vec<u8>>| {
        let at = records.len() as u32;
        records.extend(more);
        at
    };
    let set = vec![
        (252, put(index(&[(1, 1, 3), (6, 2, 12)], &skel, &[]))),
        (248, put(index(&[(6, 2, 8)], &frag, &[]))),
        (
            244,
            put(index(&[(3, 1, 1), (4, 1, 2), (6, 2, 4)], &ncx, &names)),
        ),
        (192, put(vec![fdst])),
        (108, put(vec![page(7)])),
    ];
    records[0] = head(&Head {
        version: 8,
        compression: 1,
        texts: 1,
        encryption: 0,
        set,
        exth: about(),
    });
    database(&records)
}
