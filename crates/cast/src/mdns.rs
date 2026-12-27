//! Finding Chromecasts: the question every one of them answers (multicast DNS, `_googlecast._tcp.local`).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::time::{timeout_at, Instant};

use crate::{at_home, said, At, Device, Kind};

const EVERYONE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(224, 0, 0, 251)), 5353);
const SERVICE: &str = "_googlecast._tcp.local";
const PTR: u16 = 12;
const TXT: u16 = 16;
const SRV: u16 = 33;

pub async fn search(from: &[Ipv4Addr], wait: Duration) -> Vec<Device> {
    search_at(from, EVERYONE, wait).await
}

/// The same, asking `whom` (a test's receiver answers on loopback).
pub async fn search_at(from: &[Ipv4Addr], whom: SocketAddr, wait: Duration) -> Vec<Device> {
    let until = Instant::now() + wait;
    let mut asking = tokio::task::JoinSet::new();
    for &ip in from {
        asking.spawn(async move { answers(ip, whom, until).await.unwrap_or_default() });
    }
    let mut out: HashMap<String, Device> = HashMap::new();
    while let Some(found) = asking.join_next().await {
        for d in found.unwrap_or_default() {
            out.entry(d.id.clone()).or_insert(d);
        }
    }
    out.into_values().collect()
}

async fn answers(ip: Ipv4Addr, whom: SocketAddr, until: Instant) -> std::io::Result<Vec<Device>> {
    let socket = UdpSocket::bind((ip, 0)).await?;
    let ask = question();
    socket.send_to(&ask, whom).await?;
    let again = Instant::now() + Duration::from_millis(400);
    let (mut asked_twice, mut out, mut buf) = (false, Vec::new(), [0u8; 9000]);
    loop {
        let next = if asked_twice { until } else { again.min(until) };
        match timeout_at(next, socket.recv_from(&mut buf)).await {
            Ok(Ok((n, SocketAddr::V4(who)))) => out.extend(device(&buf[..n], *who.ip())),
            Ok(_) => {}
            Err(_) if !asked_twice && next < until => {
                asked_twice = true;
                socket.send_to(&ask, whom).await?;
            }
            Err(_) => return Ok(out),
        }
    }
}

/// "Who is a Chromecast?", asking to be answered here and not to everyone (the class's top bit).
fn question() -> Vec<u8> {
    let mut q = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in SERVICE.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.push(0);
    q.extend_from_slice(&PTR.to_be_bytes());
    q.extend_from_slice(&0x8001u16.to_be_bytes());
    q
}

/// The Chromecast an answer is from. Its address is the one it answered from, whatever the answer says.
fn device(packet: &[u8], who: Ipv4Addr) -> Option<Device> {
    if !at_home(who) {
        return None;
    }
    let count = |at: usize| -> Option<usize> {
        Some(u16::from_be_bytes(packet.get(at..at + 2)?.try_into().ok()?).into())
    };
    // Answers, authorities and extras are read alike: the port and the texts come as extras.
    let (questions, records) = (count(4)?, count(6)? + count(8)? + count(10)?);
    let mut at = 12;
    for _ in 0..questions.min(8) {
        at = name(packet, at)?.1 + 4;
    }
    let (mut port, mut texts) = (None, HashMap::new());
    for _ in 0..records.min(64) {
        let (owner, after) = name(packet, at)?;
        let (kind, len) = (count(after)? as u16, count(after + 8)?);
        let data = after + 10;
        let body = packet.get(data..data + len)?;
        if owner.ends_with(SERVICE) {
            match kind {
                SRV => port = Some(u16::from_be_bytes(body.get(4..6)?.try_into().ok()?)),
                TXT => texts = pairs(body),
                _ => {}
            }
        }
        at = data + len;
    }
    let text = |key: &str, max| texts.get(key).map(|t| said(t, max)).unwrap_or_default();
    let (id, fallback) = (text("id", 64), text("md", 60));
    if id.is_empty() {
        return None;
    }
    Some(Device {
        id: format!("cast:{id}"),
        name: match text("fn", 60) {
            n if n.is_empty() && fallback.is_empty() => "Chromecast".into(),
            n if n.is_empty() => fallback.clone(),
            n => n,
        },
        model: fallback,
        kind: Kind::Chromecast,
        ip: who,
        at: At::Port(port?),
    })
}

/// A name and where it ends. Names point back at earlier ones; only ever further back, so no answer can go in circles.
fn name(packet: &[u8], from: usize) -> Option<(String, usize)> {
    let (mut at, mut end, mut out) = (from, None, String::new());
    loop {
        let len = usize::from(*packet.get(at)?);
        match len {
            0 => return Some((out, end.unwrap_or(at + 1))),
            1..=63 => {
                let label = packet.get(at + 1..at + 1 + len)?;
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(&String::from_utf8_lossy(label));
                at += 1 + len;
            }
            0xC0.. => {
                let to = (len & 0x3F) << 8 | usize::from(*packet.get(at + 1)?);
                end = end.or(Some(at + 2));
                if to >= at || out.len() > 512 {
                    return None;
                }
                at = to;
            }
            _ => return None,
        }
    }
}

/// `key=value` texts, each with its length before it.
fn pairs(mut body: &[u8]) -> HashMap<String, String> {
    let mut out = HashMap::new();
    while let Some((&len, rest)) = body.split_first() {
        let Some(one) = rest.get(..usize::from(len)) else {
            break;
        };
        if let Some((k, v)) = String::from_utf8_lossy(one).split_once('=') {
            out.insert(k.to_string(), v.to_string());
        }
        body = &rest[usize::from(len)..];
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An answer as a Chromecast writes one: the service, then its own name pointing back at it, a port and texts.
    pub(crate) fn answer(port: u16, texts: &[&str]) -> Vec<u8> {
        let mut p = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 2];
        let service = p.len() as u16;
        for label in SERVICE.split('.') {
            p.push(label.len() as u8);
            p.extend_from_slice(label.as_bytes());
        }
        p.push(0);
        let record = |p: &mut Vec<u8>, kind: u16, body: &[u8]| {
            p.extend_from_slice(&kind.to_be_bytes());
            p.extend_from_slice(&[0x80, 1, 0, 0, 0, 120]);
            p.extend_from_slice(&(body.len() as u16).to_be_bytes());
            p.extend_from_slice(body);
        };
        let mut own = vec![4];
        own.extend_from_slice(b"Cast");
        own.extend_from_slice(&(0xC000 | service).to_be_bytes());
        // The pointer's target: where "Cast" is written, inside this record's body.
        let instance = p.len() as u16 + 10;
        record(&mut p, PTR, &own);
        let pointer = (0xC000 | instance).to_be_bytes();
        p.extend_from_slice(&pointer);
        let mut srv = vec![0, 0, 0, 0];
        srv.extend_from_slice(&port.to_be_bytes());
        srv.push(0);
        record(&mut p, SRV, &srv);
        p.extend_from_slice(&pointer);
        let mut txt = Vec::new();
        for t in texts {
            txt.push(t.len() as u8);
            txt.extend_from_slice(t.as_bytes());
        }
        record(&mut p, TXT, &txt);
        p
    }

    #[test]
    fn a_chromecast_is_read_from_its_answer() {
        let who: Ipv4Addr = "192.168.1.20".parse().unwrap();
        let a = answer(
            8009,
            &[
                "id=abc123",
                "md=Chromecast Ultra",
                "fn=Living room",
                "ca=4101",
            ],
        );
        let d = device(&a, who).unwrap();
        assert_eq!(
            (d.id.as_str(), d.name.as_str(), d.model.as_str()),
            ("cast:abc123", "Living room", "Chromecast Ultra")
        );
        assert_eq!((d.ip, d.at), (who, At::Port(8009)));
        let unnamed = device(&answer(8009, &["id=x", "md=Chromecast"]), who).unwrap();
        assert_eq!(unnamed.name, "Chromecast");
        assert!(device(&answer(8009, &["md=No id"]), who).is_none());
        assert!(
            device(&a, "8.8.8.8".parse().unwrap()).is_none(),
            "not of this home"
        );
        for cut in 0..a.len() {
            let _ = device(&a[..cut], who); // never a panic, whatever is missing
        }
        // A name that points at itself.
        let mut circle = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0xC0, 12];
        circle.extend_from_slice(&[0; 16]);
        assert!(device(&circle, who).is_none());
    }

    #[test]
    fn the_question_is_a_dns_question() {
        let q = question();
        let (asked, end) = name(&q, 12).unwrap();
        assert_eq!(
            (asked.as_str(), &q[end..]),
            (SERVICE, &[0, 12, 0x80, 1][..])
        );
    }
}
