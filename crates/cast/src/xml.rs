//! The little XML a television speaks: elements by their local names, whatever prefix each maker gives them.

use quick_xml::events::Event;
use quick_xml::Reader;

/// Every element that holds text, in order, as (path of local names, text). A document that breaks part-way is read as
/// far as it goes; depth and count are bounded, since it comes from a stranger.
pub fn leaves(xml: &str) -> Vec<(String, String)> {
    let mut reader = Reader::from_str(xml);
    let mut path: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut out = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if path.len() == 24 || out.len() == 2000 {
                    break;
                }
                path.push(String::from_utf8_lossy(e.local_name().as_ref()).into_owned());
                text.clear();
            }
            Ok(Event::Text(t)) => text.push_str(&String::from_utf8_lossy(&t)),
            Ok(Event::CData(t)) => text.push_str(&escape(&String::from_utf8_lossy(&t))),
            // quick-xml gives `&amp;` as an event of its own.
            Ok(Event::GeneralRef(r)) => {
                text.push('&');
                text.push_str(&String::from_utf8_lossy(&r));
                text.push(';');
            }
            Ok(Event::End(_)) => {
                let said = quick_xml::escape::unescape(&text)
                    .map_or_else(|_| text.clone(), |s| s.into_owned());
                if !said.trim().is_empty() {
                    out.push((path.join("/"), said.trim().to_string()));
                }
                text.clear();
                path.pop();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// The first element called `name`, anywhere.
pub fn first<'a>(leaves: &'a [(String, String)], name: &str) -> Option<&'a str> {
    leaves
        .iter()
        .find(|(path, _)| path.rsplit('/').next() == Some(name))
        .map(|(_, text)| text.as_str())
}

pub fn escape(raw: &str) -> String {
    quick_xml::escape::escape(raw).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_are_read_by_their_own_names_and_text_is_unescaped() {
        let xml = r#"<?xml version="1.0"?><s:Envelope xmlns:s="x"><s:Body><u:R><RelTime>0:01:02</RelTime>
            <Title>Tom &amp; Jerry &lt;1&gt;</Title><Raw><![CDATA[a & b]]></Raw><Empty/></u:R></s:Body></s:Envelope>"#;
        let l = leaves(xml);
        assert_eq!(first(&l, "RelTime"), Some("0:01:02"));
        assert_eq!(first(&l, "Title"), Some("Tom & Jerry <1>"));
        assert_eq!(first(&l, "Raw"), Some("a & b"));
        assert_eq!(first(&l, "Empty"), None);
        assert_eq!(l[0].0, "Envelope/Body/R/RelTime");
        assert_eq!(escape("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
    }

    #[test]
    fn a_strangers_document_is_bounded() {
        assert!(leaves(&"<a>".repeat(100_000)).is_empty());
        assert_eq!(leaves(&"<a>x</a>".repeat(5000)).len(), 2000);
        assert_eq!(leaves("<a><b>x</b><c").len(), 1, "read as far as it goes");
    }
}
