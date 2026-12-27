//! UPnP's way of asking a device something: a document saying what it can do, and a question in SOAP to one of its
//! addresses. Televisions and routers are asked alike.

use std::sync::OnceLock;
use std::time::Duration;

use sinephile_metadata_api::{HttpTransport, Method, Request, Transport};
use url::Url;

use crate::said;
use crate::xml::{escape, first, leaves};

const MAX_REPLY: usize = 512 * 1024;
const PATIENCE: Duration = Duration::from_secs(5);

/// No redirects and capped replies, like every address the app did not choose.
fn http() -> &'static HttpTransport {
    static HTTP: OnceLock<HttpTransport> = OnceLock::new();
    HTTP.get_or_init(HttpTransport::untrusted)
}

/// A device's description, or any other small document of its own.
pub(crate) async fn read(url: &str) -> Option<Vec<(String, String)>> {
    let r = http()
        .send(Request::get(url).limit(MAX_REPLY).wait(PATIENCE))
        .await
        .ok()?;
    (r.status == 200).then(|| leaves(&r.body))
}

/// Where one of its services is spoken to. An address off the device is not taken.
pub(crate) fn service(url: &str, l: &[(String, String)], service: &str) -> Option<Url> {
    let base = Url::parse(url).ok()?;
    // A newer device says `:2` or `:3`, and speaks `:1` too.
    let family = service.trim_end_matches(|c: char| c.is_ascii_digit());
    let at = l
        .iter()
        .position(|(p, t)| p.ends_with("service/serviceType") && t.starts_with(family))?;
    let control = l[at..]
        .iter()
        .skip(1)
        .take_while(|(p, _)| !p.ends_with("service/serviceType"))
        .find(|(p, _)| p.ends_with("service/controlURL"))?;
    let joined = base.join(&control.1).ok()?;
    (joined.scheme() == "http" && joined.host_str() == base.host_str()).then_some(joined)
}

/// One question. `Err` holds what the device said was wrong, or nothing when it did not answer.
pub(crate) async fn call(
    url: &Url,
    service: &str,
    action: &str,
    with: &[(&str, &str)],
) -> Result<Vec<(String, String)>, Option<String>> {
    let args: String = with
        .iter()
        .map(|(k, v)| format!("<{k}>{}</{k}>", escape(v)))
        .collect();
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
         <u:{action} xmlns:u=\"{service}\">{args}</u:{action}></s:Body></s:Envelope>"
    );
    let request = Request {
        method: Method::Post,
        url: url.to_string(),
        body: Some(body),
        headers: vec![
            ("content-type".into(), "text/xml; charset=\"utf-8\"".into()),
            ("soapaction".into(), format!("\"{service}#{action}\"")),
        ],
        max_body_bytes: Some(MAX_REPLY),
        timeout: Some(PATIENCE),
    };
    let r = http().send(request).await.map_err(|_| None)?;
    let l = leaves(&r.body);
    if r.status == 200 {
        return Ok(l);
    }
    Err(Some(
        first(&l, "errorDescription")
            .map(|e| said(e, 120))
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| format!("it answered {}", r.status)),
    ))
}
