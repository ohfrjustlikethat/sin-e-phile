//! What a log may say of an address: who it is, and nothing after that. A television service, an add-on or a debrid
//! service writes the person's password or key into the address itself, mpv repeats the whole of it when something goes
//! wrong, and a log is what somebody attaches to a bug report.

/// `text` with every web address cut down to its host. The app's own server on this PC, and files, stay as they are.
pub fn quiet(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let scheme = rest[..at]
            .rfind(|c: char| !c.is_ascii_alphanumeric())
            .map_or(0, |i| {
                i + rest[i..].chars().next().map_or(1, char::len_utf8)
            });
        let from = at + 3;
        let end = rest[from..]
            .find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | '<' | '>' | ')' | ']'))
            .map_or(rest.len(), |i| from + i);
        let said = &rest[from..end];
        // Whoever signs in is in front of the host, before an `@`.
        let host = said.split(['/', '?', '#']).next().unwrap_or_default();
        let host = host.rsplit('@').next().unwrap_or(host);
        let here = ["127.0.0.1", "localhost", "[::1]"]
            .iter()
            .any(|h| host.starts_with(h));
        out.push_str(&rest[..from]);
        if here || &rest[scheme..at] == "file" {
            out.push_str(said);
        } else {
            out.push_str(host);
            if host.len() < said.len() {
                out.push_str("/…");
            }
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::quiet;

    #[test]
    fn an_address_is_only_its_host() {
        for (said, quieter) in [
            (
                "[ffmpeg] http: HTTP error 404 for http://tv.example:8080/live/ann/secret/22.ts?x=1",
                "[ffmpeg] http: HTTP error 404 for http://tv.example:8080/…",
            ),
            (
                "Failed to open https://ann:secret@tv.example/a.m3u8, trying 'rtmp://b.example/k3y'.",
                "Failed to open https://tv.example/… trying 'rtmp://b.example/…'.",
            ),
            ("Opening https://tv.example", "Opening https://tv.example"),
            ("http://127.0.0.1:9000/stream/ab12/0 stalled", "http://127.0.0.1:9000/stream/ab12/0 stalled"),
            ("Cannot open file file:///D:/Films/Heat.mkv", "Cannot open file file:///D:/Films/Heat.mkv"),
            ("Página não encontrada: http://tv.example/ç/s", "Página não encontrada: http://tv.example/…"),
            ("no address here", "no address here"),
        ] {
            assert_eq!(quiet(said), quieter);
        }
    }
}
