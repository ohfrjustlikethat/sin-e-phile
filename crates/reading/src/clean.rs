//! A book's pages of words as HTML that is safe to put in the app's own page.
//!
//! An EPUB or a MOBI is a web site from a stranger. It can carry scripts, forms, frames, addresses to fetch and styles
//! that draw over anything. None of that gets through: what comes out is written here, from a short list of elements and
//! of what they may say, and everything else is left behind with its words kept. The publisher's layout goes too, for
//! the reader sets the type itself. What carries meaning stays: italics, a centred line, small capitals.

use std::collections::HashMap;

use dom_query::{Document, NodeRef};

/// What a rule can say of words, one letter each, as they are written on the element (`data-s="i c"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look(u16);

impl Look {
    const ALL: [(u16, char); 10] = [
        (1, 'i'),   // italic
        (2, 'b'),   // bold
        (4, 'c'),   // centred
        (8, 'r'),   // to the right
        (16, 'k'),  // small capitals
        (32, 'u'),  // underlined
        (64, 'x'),  // struck through
        (128, 'p'), // above the line
        (256, 'd'), // below it
        (512, 'n'), // its first line is not set in
    ];

    fn with(self, letter: char) -> Self {
        Self(
            self.0
                | Self::ALL
                    .iter()
                    .find(|(_, l)| *l == letter)
                    .map_or(0, |(bit, _)| *bit),
        )
    }

    fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn written(self) -> String {
        let letters: Vec<String> = Self::ALL
            .iter()
            .filter(|(bit, _)| self.0 & bit != 0)
            .map(|(_, l)| l.to_string())
            .collect();
        letters.join(" ")
    }
}

/// What a book's style sheets say of its classes, as far as it is kept.
#[derive(Debug, Clone, Default)]
pub struct Styles {
    /// `class` or `element.class` or `element`.
    rules: HashMap<String, Look>,
}

impl Styles {
    /// Rules for one class or element; anything finer than that is left out.
    pub fn read(sheets: &[String]) -> Self {
        let mut styles = Self::default();
        for sheet in sheets {
            let sheet = without_notes(sheet);
            let mut rest = sheet.as_str();
            while let Some(open) = rest.find('{') {
                let selectors = rest[..open].trim();
                let body = &rest[open + 1..];
                // `@media` holds rules of its own; its own braces are stepped into, `@font-face` and the like say nothing here.
                if selectors.starts_with("@media") {
                    rest = body;
                    continue;
                }
                let close = body.find('}').unwrap_or(body.len());
                let look = said(&body[..close]);
                if look != Look::default() {
                    for selector in selectors.rsplit(['}', ';']).next().unwrap_or("").split(',') {
                        let selector = selector.trim().to_ascii_lowercase();
                        if !selector.is_empty()
                            && !selector.contains([' ', '>', ':', '#', '[', '+', '~', '*', '@'])
                        {
                            let place = styles
                                .rules
                                .entry(selector.trim_start_matches('.').to_owned())
                                .or_default();
                            *place = place.and(look);
                        }
                    }
                }
                rest = body.get(close + 1..).unwrap_or("");
            }
        }
        styles
    }

    fn of(&self, element: &str, class: &str) -> Look {
        let mut look = self.rules.get(element).copied().unwrap_or_default();
        for class in class.split_whitespace() {
            let class = class.to_ascii_lowercase();
            for key in [format!("{element}.{class}"), class] {
                look = look.and(self.rules.get(&key).copied().unwrap_or_default());
            }
        }
        look
    }
}

fn without_notes(sheet: &str) -> String {
    let mut out = String::with_capacity(sheet.len());
    let mut rest = sheet;
    while let Some(at) = rest.find("/*") {
        out.push_str(&rest[..at]);
        rest = rest[at..]
            .find("*/")
            .map_or("", |end| &rest[at + end + 2..]);
    }
    out.push_str(rest);
    out
}

/// What `font-style: italic; text-align: center` says.
fn said(rules: &str) -> Look {
    let mut look = Look::default();
    for rule in rules.split(';') {
        let Some((name, value)) = rule.split_once(':') else {
            continue;
        };
        let value = value
            .trim()
            .trim_end_matches("!important")
            .trim()
            .to_ascii_lowercase();
        let letter = match (name.trim().to_ascii_lowercase().as_str(), value.as_str()) {
            ("font-style", "italic" | "oblique") => 'i',
            ("font-weight", v)
                if matches!(v, "bold" | "bolder") || v.parse::<u32>().is_ok_and(|w| w >= 600) =>
            {
                'b'
            }
            ("text-align", "center") => 'c',
            ("text-align", "right" | "end") => 'r',
            ("font-variant" | "font-variant-caps", "small-caps" | "all-small-caps") => 'k',
            ("text-decoration" | "text-decoration-line", v) if v.contains("underline") => 'u',
            ("text-decoration" | "text-decoration-line", v) if v.contains("line-through") => 'x',
            ("vertical-align", "super" | "text-top" | "top") => 'p',
            ("vertical-align", "sub") => 'd',
            ("text-indent", v)
                if v.trim_end_matches(|c: char| c.is_alphabetic() || c == '%')
                    .parse::<f32>()
                    .is_ok_and(|n| n == 0.0) =>
            {
                'n'
            }
            _ => continue,
        };
        look = look.with(letter);
    }
    look
}

/// A picture as the page shows it: its number in the book and its size, so that it has its room before it comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub number: usize,
    pub width: u32,
    pub height: u32,
}

/// What a page's addresses mean in the book it is in.
pub trait Places {
    fn picture(&mut self, address: &str) -> Option<Shown>;
    /// The part and anchor a link leads to: `12` or `12:note3`. `None` leaves its words and takes the link.
    fn link(&mut self, address: &str) -> Option<String>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub html: String,
    /// Characters of text, white space between words counted as one.
    pub chars: usize,
    pub pictures: usize,
    /// Where each anchor is, in characters from the start.
    pub anchors: Vec<(String, usize)>,
}

/// Elements kept under their own name; those whose place in the text is remembered (`data-c`) are the second list.
const KEPT: &[&str] = &[
    "span", "br", "hr", "ul", "ol", "dl", "em", "i", "strong", "b", "u", "s", "small", "sub",
    "sup", "cite", "q", "code", "abbr", "ruby", "rb", "rt", "rp", "table", "thead", "tbody",
    "tfoot", "tr", "figure", "bdo", "bdi",
];
const PLACED: &[&str] = &[
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "li",
    "dt",
    "dd",
    "pre",
    "td",
    "th",
    "caption",
    "figcaption",
    "div",
];
/// Elements that go with everything inside them.
const GONE: &[&str] = &[
    "script", "style", "head", "title", "iframe", "frame", "object", "embed", "applet", "form",
    "input", "button", "textarea", "select", "video", "audio", "source", "track", "noscript",
    "template", "link", "meta", "base", "canvas", "map", "area", "dialog",
];
/// And those that are only another word for one that is kept.
fn renamed(name: &str) -> Option<&'static str> {
    Some(match name {
        "section" | "article" | "aside" | "header" | "footer" | "nav" | "main" | "center"
        | "address" | "hgroup" | "body" => "div",
        "font" | "tt" | "kbd" | "samp" | "var" | "big" | "time" | "mark" | "dfn" => "span",
        "strike" | "del" => "s",
        "ins" => "u",
        _ => return None,
    })
}

enum Step<'a> {
    Into(NodeRef<'a>),
    Close(&'static str),
}

fn inside<'a>(steps: &mut Vec<Step<'a>>, node: &NodeRef<'a>) {
    steps.extend(node.children_it(true).map(Step::Into));
}

/// Clean one page. `part` is its number in the book: anchors carry it, so that two pages may both have a `note1`, and so
/// that nothing in a book can take the name of something in the app.
pub fn clean(html: &str, part: usize, styles: &Styles, places: &mut dyn Places) -> Cleaned {
    let document = Document::from(opened(html));
    let mut out = Cleaned::default();
    let Some(body) = document.body() else {
        return out;
    };
    let mut gap = true;
    // A stack of its own: a page of ten thousand nested elements must not be ten thousand calls deep.
    let mut steps: Vec<Step> = vec![Step::Into(body)];
    let mut open = 0usize;
    while let Some(step) = steps.pop() {
        let node = match step {
            Step::Into(node) => node,
            Step::Close(name) => {
                out.html.push_str("</");
                out.html.push_str(name);
                out.html.push('>');
                open -= 1;
                gap |= PLACED.contains(&name);
                continue;
            }
        };
        if node.is_text() {
            let text = node.text();
            for c in text.chars() {
                if c.is_whitespace() && c != '\u{a0}' {
                    out.chars += usize::from(!gap);
                    gap = true;
                } else {
                    out.chars += 1;
                    gap = false;
                }
            }
            write_text(&mut out.html, &text);
            continue;
        }
        let Some(name) = node
            .node_name()
            .filter(|_| node.is_element())
            .map(|n| n.to_ascii_lowercase())
        else {
            continue;
        };
        let of = |attribute: &str| {
            node.attr(attribute)
                .map(|v| v.to_string())
                .unwrap_or_default()
        };
        if GONE.contains(&name.as_str()) {
            continue;
        }
        if name == "img" || name == "image" {
            let address = [
                of("src"),
                of("xlink:href"),
                of("href"),
                of("recindex"),
                of("hirecindex"),
            ]
            .into_iter()
            .find(|a| !a.is_empty());
            if let Some(shown) = address.and_then(|a| places.picture(&a)) {
                out.html.push_str(&format!(
                    r#"<img src="picture:{}" width="{}" height="{}" data-c="{}" alt=""#,
                    shown.number, shown.width, shown.height, out.chars
                ));
                write_text(&mut out.html, &of("alt"));
                out.html.push_str("\">");
                out.pictures += 1;
            }
            continue;
        }
        let kept: Option<&'static str> = KEPT
            .iter()
            .chain(PLACED)
            .find(|k| **k == name)
            .copied()
            .or_else(|| renamed(&name))
            .or_else(|| (name == "a").then_some("a"));
        let anchor = Some(of("id"))
            .filter(|id| !id.is_empty())
            .or_else(|| Some(of("name")).filter(|n| name == "a" && !n.is_empty()));
        if let Some(anchor) = &anchor {
            out.anchors.push((anchor.clone(), out.chars));
        }
        // Past any depth a book has, elements add nothing: their words are kept.
        let Some(kept) = kept.filter(|_| open < 200) else {
            if anchor.is_some() {
                write_anchor(&mut out.html, part, anchor.as_deref());
            }
            inside(&mut steps, &node);
            continue;
        };
        out.html.push('<');
        out.html.push_str(kept);
        if let Some(anchor) = &anchor {
            out.html.push_str(&format!(r#" id="{}""#, id(part, anchor)));
        }
        let mut look = styles.of(&name, &of("class")).and(said(&of("style")));
        match (name.as_str(), of("align").to_ascii_lowercase().as_str()) {
            ("center", _) | (_, "center" | "middle") => look = look.with('c'),
            (_, "right") => look = look.with('r'),
            _ => {}
        }
        if look != Look::default() {
            out.html
                .push_str(&format!(r#" data-s="{}""#, look.written()));
        }
        if PLACED.contains(&kept) {
            out.html.push_str(&format!(r#" data-c="{}""#, out.chars));
        }
        if kept == "a" {
            if let Some(to) = Some(of("href"))
                .filter(|h| !h.is_empty())
                .and_then(|h| places.link(&h))
            {
                out.html.push_str(r#" data-to=""#);
                write_text(&mut out.html, &to);
                out.html.push_str(r#"" role="link" tabindex="-1""#);
            }
        }
        for (attribute, allowed) in [
            ("colspan", 1..=50u32),
            ("rowspan", 1..=200),
            ("start", 1..=100_000),
        ] {
            if let Some(n) = of(attribute)
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|n| allowed.contains(n))
            {
                out.html.push_str(&format!(r#" {attribute}="{n}""#));
            }
        }
        if let Some(dir) = ["rtl", "ltr"]
            .into_iter()
            .find(|d| of("dir").eq_ignore_ascii_case(d))
        {
            out.html.push_str(&format!(r#" dir="{dir}""#));
        }
        let lang = Some(of("lang"))
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| of("xml:lang"));
        if (2..=12).contains(&lang.len())
            && lang.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            out.html.push_str(&format!(r#" lang="{lang}""#));
        }
        out.html.push('>');
        if matches!(kept, "br" | "hr") {
            continue;
        }
        gap |= PLACED.contains(&kept);
        open += 1;
        steps.push(Step::Close(kept));
        inside(&mut steps, &node);
    }
    out
}

/// An anchor's name in the app's page.
pub fn id(part: usize, anchor: &str) -> String {
    let safe: String = anchor
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    format!("part{part}-{safe}")
}

fn write_anchor(out: &mut String, part: usize, anchor: Option<&str>) {
    if let Some(anchor) = anchor {
        out.push_str(&format!(r#"<span id="{}"></span>"#, id(part, anchor)));
    }
}

fn write_text(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Controls mean nothing in a page, and a few of them end a line of text early.
            c if c.is_control() && !matches!(c, '\n' | '\t' | '\r') => {}
            c => out.push(c),
        }
    }
}

/// XHTML may close an element in its own tag (`<title/>`, `<a id="p4"/>`); HTML reads that as opened and never closed,
/// and a whole book has gone into its title that way. Each is closed as HTML would.
fn opened(html: &str) -> String {
    const VOID: &[&str] = &[
        "br", "hr", "img", "image", "input", "link", "meta", "area", "base", "col", "embed",
        "source", "track", "wbr", "param",
    ];
    let mut out = String::with_capacity(html.len() + html.len() / 64);
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = tag_end(rest) else { break };
        let tag = &rest[..=end];
        rest = &rest[end + 1..];
        let name: String = tag[1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '-')
            .collect();
        if tag.ends_with("/>")
            && !name.is_empty()
            && !VOID.contains(&name.to_ascii_lowercase().as_str())
        {
            out.push_str(&tag[..tag.len() - 2]);
            out.push_str("></");
            out.push_str(&name);
            out.push('>');
        } else {
            out.push_str(tag);
        }
    }
    out.push_str(rest);
    out
}

/// Where a tag ends, `>` inside quotes not counted. A comment ends with its own sign.
fn tag_end(tag: &str) -> Option<usize> {
    if tag.starts_with("<!--") {
        return tag.find("-->").map(|at| at + 2);
    }
    let mut quote = None;
    for (at, c) in tag.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(at),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            // An apostrophe in running text after a stray `<`: not a tag.
            (_, '<') if at > 0 && quote.is_none() => return Some(at - 1),
            _ => {}
        }
    }
    // A quote never closed: the tag ends at its first `>`.
    tag.find('>')
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Here;
    impl Places for Here {
        fn picture(&mut self, address: &str) -> Option<Shown> {
            address.starts_with("img/").then_some(Shown {
                number: 7,
                width: 40,
                height: 30,
            })
        }
        fn link(&mut self, address: &str) -> Option<String> {
            address.strip_prefix('#').map(|a| format!("0:{a}"))
        }
    }

    fn cleaned(html: &str) -> Cleaned {
        clean(html, 0, &Styles::default(), &mut Here)
    }

    #[test]
    fn nothing_that_runs_fetches_or_draws_over_the_app_gets_through() {
        for bad in [
            "<script>steal()</script>",
            "<script/>",
            "<p onclick='steal()' style='position:fixed;background:url(http://tv.example/x)'>a</p>",
            "<img src='http://tv.example/x.png' onerror='steal()'>",
            "<img src='img/a.png' onload='steal()'>",
            "<a href='javascript:steal()'>a</a>",
            "<a href='http://tv.example/'>a</a>",
            "<iframe src='http://tv.example/'></iframe>",
            "<svg><script>steal()</script><foreignObject><iframe src='http://tv.example'/></foreignObject></svg>",
            "<svg onload='steal()'><a xlink:href='javascript:steal()'>a</a></svg>",
            "<form action='http://tv.example/'><input name='password'></form>",
            "<object data='http://tv.example/'></object><embed src='http://tv.example/'>",
            "<style>@import 'http://tv.example/x.css'</style>",
            "<link rel='stylesheet' href='http://tv.example/x.css'>",
            "<meta http-equiv='refresh' content='0;url=http://tv.example/'>",
            "<base href='http://tv.example/'>",
            "<p>&lt;script&gt;steal()&lt;/script&gt;</p>",
            "<img alt='\"><script>steal()</script>' src='img/a.png'>",
            "<p lang='\"><script>steal()</script>'>a</p>",
            "<p id='\"><script>steal()</script>'>a</p>",
            "<math><mtext><img src=x onerror=steal()></mtext></math>",
            "<noscript><p title=\"</noscript><img src=x onerror=steal()>\">",
            "<svg></p><style><a title=\"</style><img src=x onerror=steal()>\">",
            "<template><img src=x onerror=steal()></template>",
        ] {
            let html = cleaned(bad).html;
            // Whatever is written as a tag is one of the list, with only what may be said of it.
            let mut rest = html.as_str();
            while let Some(at) = rest.find('<') {
                let end = rest[at..].find('>').unwrap() + at;
                let tag = &rest[at + 1..end];
                let name = tag.trim_start_matches('/').split(' ').next().unwrap();
                assert!(KEPT.contains(&name) || PLACED.contains(&name) || ["a", "img"].contains(&name), "{bad}\n{html}");
                for attribute in tag.split('"').step_by(2).skip(usize::from(tag.starts_with('/'))) {
                    let attribute = attribute.rsplit(' ').next().unwrap().trim_end_matches('=');
                    assert!(
                        ["", "id", "src", "width", "height", "data-c", "data-s", "data-to", "role", "tabindex", "alt", "lang", "dir"].contains(&attribute)
                            || attribute == name,
                        "{attribute} in {html}"
                    );
                }
                rest = &rest[end + 1..];
            }
            assert!(!html.contains("tv.example") && !html.contains("javascript:"), "{bad}\n{html}");
        }
    }

    #[test]
    fn the_words_and_what_they_mean_stay() {
        let styles = Styles::read(&["/* .x {font-style:italic} */ .thought, p.said { font-style: italic } h2 {text-align:center} .n{text-indent:0em}\
            @media print { .loud { font-weight: 700; } } p > .x { font-weight: bold } @font-face { font-family: X }".into()]);
        let html = "<html><head><title/></head><body class='b'><h2>One</h2><p class='thought n'>He <em>knew</em>&nbsp;it.</p>\
            <p class='said loud'>“No.”</p><section><a id='x'/><p>Two<sup><a href='#x'>1</a></sup></p></section></body></html>";
        let c = clean(html, 3, &styles, &mut Here);
        assert_eq!(
            c.html,
            "<div data-c=\"0\"><h2 data-s=\"c\" data-c=\"0\">One</h2><p data-s=\"i n\" data-c=\"3\">He <em>knew</em>\u{a0}it.</p>\
             <p data-s=\"i b\" data-c=\"14\">“No.”</p><div data-c=\"19\"><a id=\"part3-x\"></a><p data-c=\"19\">Two<sup><a data-to=\"0:x\" role=\"link\" \
             tabindex=\"-1\">1</a></sup></p></div></div>"
        );
        assert_eq!(c.chars, 23);
        assert_eq!(c.anchors, [("x".to_owned(), 19)]);
    }

    #[test]
    fn a_place_named_the_old_way_is_a_place() {
        let c = cleaned("<p>One</p><a name='x'></a><p name='y'>Two</p><a name=''>.</a>");
        assert_eq!(c.anchors, [("x".to_owned(), 3)]);
    }

    #[test]
    fn the_language_and_direction_of_a_passage_stay() {
        for (html, said) in [
            ("<p lang='ja'>猫</p>", " lang=\"ja\""),
            ("<p xml:lang='pt-BR'>gato</p>", " lang=\"pt-BR\""),
            (
                "<p dir='RTL' lang='he'>חתול</p>",
                " dir=\"rtl\" lang=\"he\"",
            ),
            ("<p lang='x'>cat</p>", ""),
            ("<p lang='en us' dir='up'>cat</p>", ""),
        ] {
            let c = cleaned(html);
            assert!(
                c.html.contains(&format!("<p data-c=\"0\"{said}>")),
                "{html}: {}",
                c.html
            );
        }
    }

    #[test]
    fn a_picture_has_its_room_and_one_that_is_not_there_is_left_out() {
        let c = cleaned("<p><img src='img/a.png' alt='A &quot;ferry&quot;'/><img src='gone.png'/></p><svg><image xlink:href='img/b.png' width='9'/></svg>");
        assert_eq!(c.pictures, 2);
        assert!(c.html.contains(r#"<img src="picture:7" width="40" height="30" data-c="0" alt="A &quot;ferry&quot;">"#), "{}", c.html);
        assert!(!c.html.contains("gone"));
    }

    #[test]
    fn an_element_closed_in_its_own_tag_does_not_swallow_the_book() {
        for html in [
            "<title/><p>Words</p>",
            "<script src='x'/><p>Words</p>",
            "<a id='1'/><p>Words</p>",
            "<textarea/><p>Words</p>",
            "<!-- <p/> > --><p>Words</p>",
        ] {
            assert!(
                cleaned(html).html.contains(">Words</p>"),
                "{html}: {}",
                cleaned(html).html
            );
        }
    }

    #[test]
    fn a_page_nested_ten_thousand_deep_is_read() {
        let html = format!("{}Words{}", "<div>".repeat(10_000), "</div>".repeat(10_000));
        assert_eq!(cleaned(&html).chars, 5);
        let html = format!("{}Words", "<b>".repeat(10_000));
        assert_eq!(cleaned(&html).chars, 5);
        for odd in [
            "<",
            "<p",
            "<p class='",
            "a < b > c",
            "<p>it's < 3 'x</p>",
            "</p>",
            "&#0;&#xD800;",
            "",
        ] {
            cleaned(odd);
        }
    }

    #[test]
    fn styles_that_are_odd_say_nothing() {
        for odd in [
            "{",
            "}",
            ".a{",
            ".a}",
            "@media",
            "@media {",
            "/*",
            ".a{color}",
            ".a{:}",
            "a{b:c}}}}{{{",
            ".x{font-style:italic",
        ] {
            Styles::read(&[odd.into()]);
        }
        let styles = Styles::read(&[
            ".x{font-style:italic".into(),
            "@import url(a.css); .y { text-align: center !important }".into(),
        ]);
        assert_eq!(styles.of("p", "x y").written(), "i c");
    }
}
