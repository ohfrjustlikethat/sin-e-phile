//! Finding DLNA televisions: a question to everyone on the network (SSDP), and each answer's own description.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::time::{timeout_at, Instant};

use crate::{at_home, dlna, Device};

const EVERYONE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(239, 255, 255, 250)), 1900);
const RENDERER: &str = "urn:schemas-upnp-org:device:MediaRenderer:1";
/// Descriptions read from one search: a home has a few televisions, a flood is not a home.
const MOST: usize = 32;

/// Routers, by the same question.
const GATEWAY: &str = "urn:schemas-upnp-org:device:InternetGatewayDevice:1";

/// Ask from each of this PC's addresses, and describe whoever answers within `wait`.
pub async fn search(from: &[Ipv4Addr], wait: Duration) -> Vec<Device> {
    search_at(from, EVERYONE, wait).await
}

/// The same, asking `whom` (a test's television answers on loopback).
pub async fn search_at(from: &[Ipv4Addr], whom: SocketAddr, wait: Duration) -> Vec<Device> {
    let places = places(RENDERER, from, whom, wait).await;
    let mut describing = tokio::task::JoinSet::new();
    for url in places {
        describing.spawn(async move { dlna::describe(&url).await });
    }
    let mut out = Vec::new();
    while let Some(device) = describing.join_next().await {
        out.extend(device.ok().flatten());
    }
    out
}

/// Where the house's routers describe themselves.
pub(crate) async fn gateways(
    from: &[Ipv4Addr],
    whom: Option<SocketAddr>,
    wait: Duration,
) -> Vec<String> {
    places(GATEWAY, from, whom.unwrap_or(EVERYONE), wait).await
}

async fn places(
    kind: &'static str,
    from: &[Ipv4Addr],
    whom: SocketAddr,
    wait: Duration,
) -> Vec<String> {
    let until = Instant::now() + wait;
    let mut asking = tokio::task::JoinSet::new();
    for &ip in from {
        asking.spawn(async move { answers(kind, ip, whom, until).await.unwrap_or_default() });
    }
    let mut places = HashSet::new();
    while let Some(found) = asking.join_next().await {
        places.extend(found.unwrap_or_default());
    }
    places.into_iter().take(MOST).collect()
}

/// The descriptions' addresses that came back.
async fn answers(
    kind: &str,
    ip: Ipv4Addr,
    whom: SocketAddr,
    until: Instant,
) -> std::io::Result<HashSet<String>> {
    let socket = UdpSocket::bind((ip, 0)).await?;
    socket.set_multicast_ttl_v4(4)?;
    let ask = format!(
        "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: {kind}\r\n\r\n"
    );
    // Said twice: nothing on a network promises that a datagram arrives.
    socket.send_to(ask.as_bytes(), whom).await?;
    let again = Instant::now() + Duration::from_millis(400);
    let (mut asked_twice, mut out, mut buf) = (false, HashSet::new(), [0u8; 4096]);
    loop {
        let next = if asked_twice { until } else { again.min(until) };
        match timeout_at(next, socket.recv_from(&mut buf)).await {
            Ok(Ok((n, SocketAddr::V4(who)))) => {
                out.extend(location(&buf[..n], *who.ip()));
            }
            // Windows reports an earlier datagram's refusal here; it says nothing about the next.
            Ok(_) => {}
            Err(_) if !asked_twice && next < until => {
                asked_twice = true;
                socket.send_to(ask.as_bytes(), whom).await?;
            }
            Err(_) => return Ok(out),
        }
    }
}

/// The description's address in an answer. It must be the answerer's own: one that points elsewhere would have this PC
/// ask some other machine, or itself, for whatever a stranger likes.
fn location(answer: &[u8], who: Ipv4Addr) -> Option<String> {
    let text = std::str::from_utf8(answer).ok()?;
    let mut lines = text.split("\r\n");
    if !lines.next()?.starts_with("HTTP/1.1 200") || !at_home(who) {
        return None;
    }
    let raw = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("location"))?
        .1
        .trim();
    let url = url::Url::parse(raw)
        .ok()
        .filter(|u| u.as_str().len() <= 512)?;
    let its_own = url.host_str()?.parse() == Ok(who);
    (url.scheme() == "http" && its_own).then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_must_be_on_the_device_that_answered() {
        let who: Ipv4Addr = "192.168.1.9".parse().unwrap();
        let answer = |loc: &str| {
            format!("HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLocation: {loc}\r\nST: x\r\n\r\n")
        };
        let read = |loc: &str| location(answer(loc).as_bytes(), who);
        assert_eq!(
            read("http://192.168.1.9:8080/d.xml").as_deref(),
            Some("http://192.168.1.9:8080/d.xml")
        );
        for bad in [
            "http://192.168.1.1/admin",
            "http://127.0.0.1:9/d.xml",
            "https://192.168.1.9/d.xml",
            "file:///c:/x",
            "tv.example",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
        assert_eq!(
            location(
                answer("http://8.8.8.8/d.xml").as_bytes(),
                "8.8.8.8".parse().unwrap()
            ),
            None,
            "not of this home"
        );
        assert_eq!(
            location(
                b"NOTIFY * HTTP/1.1\r\nLocation: http://192.168.1.9/d.xml\r\n\r\n",
                who
            ),
            None
        );
    }
}
