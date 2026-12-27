//! Playing on another screen of the house (Phase 27, ADR-0070): a television that speaks DLNA, or a Chromecast.
//!
//! The app stays the remote. It finds the device ([`discover`]), decides what the device can play as it is
//! ([`plan`]), hands it the film over the home network, to that device only, and from then on asks it where it is and
//! tells it what to do ([`Remote`]).
//!
//! **Everything on the network is a stranger.** A device is believed about itself and nothing else: what it says is
//! capped, its addresses must be its own, and it is never sent anywhere the person did not choose.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

use tokio::sync::{mpsc, watch};

pub mod chromecast;
pub mod dlna;
pub mod mdns;
pub mod plan;
pub mod router;
pub mod serve;
pub mod session;
mod soap;
pub mod ssdp;
pub mod stage;
pub mod xml;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CastError {
    #[error("{0} is not answering")]
    Gone(String),
    #[error("{0} would not play this: {1}")]
    Refused(String, String),
}

/// Which way a device is spoken to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Dlna,
    Chromecast,
}

/// A device found on this network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Its own id, the same from one day to the next.
    pub id: String,
    /// The name its owner gave it.
    pub name: String,
    /// "Chromecast Ultra", "BRAVIA": empty when it does not say.
    pub model: String,
    pub kind: Kind,
    pub ip: Ipv4Addr,
    /// Where it is spoken to: a DLNA device's description, or a Chromecast's port.
    pub at: At,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum At {
    Description(String),
    Port(u16),
}

/// What a device is asked to play.
#[derive(Debug, Clone, PartialEq)]
pub struct Load {
    pub url: String,
    pub content_type: String,
    pub title: String,
    /// The whole length, when it is known: a film being converted has none of its own.
    pub length: Option<f64>,
    /// Where in the film to begin. For one being converted this is always 0 and `offset` says where it was cut.
    pub start: f64,
    /// Seconds of the film before what `url` serves.
    pub offset: f64,
    /// Whether the device may ask for any part of it.
    pub seekable: bool,
    /// Subtitles beside the picture (WebVTT), for a device that can draw them.
    pub subtitles: Option<String>,
}

/// What the person asks of the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    Load(Load),
    Play,
    Pause,
    /// Seconds into the film.
    Seek(f64),
    /// 0 to 1.
    Volume(f64),
    /// Stop, and let go of the screen.
    Stop,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Phase {
    /// Asked, and not playing yet.
    #[default]
    Loading,
    Playing,
    Paused,
    /// It reached the end.
    Ended,
    /// Somebody stopped it with the television's own remote, or put something else on.
    Taken,
    /// It would not play this, or has stopped answering: why, in words.
    Failed(String),
}

/// What the screen last said.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub phase: Phase,
    /// Seconds into the film.
    pub at: f64,
    pub length: Option<f64>,
    /// 0 to 1, when it says.
    pub volume: Option<f64>,
}

/// A device being driven. Dropped, it is let go of: the film goes on until told to [`Do::Stop`].
pub struct Remote {
    asks: mpsc::Sender<Do>,
    pub seen: watch::Receiver<Seen>,
}

impl Remote {
    pub(crate) fn new(asks: mpsc::Sender<Do>, seen: watch::Receiver<Seen>) -> Self {
        Self { asks, seen }
    }

    /// Ask. False when the device is no longer driven.
    pub async fn ask(&self, what: Do) -> bool {
        self.asks.send(what).await.is_ok()
    }

    pub fn now(&self) -> Seen {
        self.seen.borrow().clone()
    }
}

/// Take hold of a device. It is asked to play nothing until [`Do::Load`].
pub async fn connect(device: &Device) -> Result<Remote, CastError> {
    match &device.at {
        At::Description(url) => dlna::connect(device, url).await,
        At::Port(port) => chromecast::connect(device, *port).await,
    }
}

/// Every device that answers within `wait`, by name; both kinds are asked at once.
pub async fn discover(wait: std::time::Duration) -> Vec<Device> {
    let from = addresses();
    let (tvs, casts) = tokio::join!(ssdp::search(&from, wait), mdns::search(&from, wait));
    let mut out = tvs;
    out.extend(casts);
    out.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// This PC's own addresses on home networks, one search from each: a PC with a VPN or a virtual machine has several, and
/// Windows would search only the first. The one the rest of the world is reached from comes first; one of an adapter that
/// is not connected is no address at all.
pub fn addresses() -> Vec<Ipv4Addr> {
    use network_interface::{NetworkInterface, NetworkInterfaceConfig};
    let mut out: Vec<Ipv4Addr> = NetworkInterface::show()
        .unwrap_or_default()
        .into_iter()
        .flat_map(|n| n.addr)
        .filter_map(|a| match a.ip() {
            IpAddr::V4(ip) if at_home(ip) && !ip.is_loopback() => Some(ip),
            _ => None,
        })
        .filter(|ip| UdpSocket::bind((*ip, 0)).is_ok())
        .collect();
    // An address nobody has (RFC 5737): asking the way to it sends nothing.
    let main = facing(Ipv4Addr::new(192, 0, 2, 1)).ok();
    out.sort_by_key(|ip| (Some(*ip) != main, *ip));
    out.dedup();
    out
}

/// Whether an address is of a home network (or this PC): nothing beyond is ever spoken to.
pub fn at_home(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_loopback()
}

/// This PC's address as `device` sees it: the one it can fetch the film from. Nothing is sent.
pub fn facing(device: Ipv4Addr) -> std::io::Result<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.connect((device, 9))?;
    match socket.local_addr()?.ip() {
        IpAddr::V4(ip) => Ok(ip),
        IpAddr::V6(_) => Err(std::io::Error::other("no IPv4 address")),
    }
}

/// A device's own words, made safe to show: control characters out, at most `max` characters.
pub(crate) fn said(raw: &str, max: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'))
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

/// `h:mm:ss`, as UPnP writes a place in a film.
pub(crate) fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Seconds from `h:mm:ss(.f)`; None for `NOT_IMPLEMENTED` and the like.
pub(crate) fn seconds(clock: &str) -> Option<f64> {
    let mut parts = clock.trim().split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    let s: f64 = s.parse().ok()?;
    (m < 60 && (0.0..60.0).contains(&s)).then(|| f64::from(h * 3600 + m * 60) + s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_a_film_is_written_as_upnp_writes_it_and_read_back() {
        assert_eq!(clock(5025.9), "1:23:45");
        assert_eq!(clock(-3.0), "0:00:00");
        assert_eq!(seconds("1:23:45"), Some(5025.0));
        assert_eq!(seconds("00:00:07.500"), Some(7.5));
        for odd in [
            "NOT_IMPLEMENTED",
            "",
            "1:23",
            "0:61:00",
            "0:00:60",
            "1:2:3:4",
            "0:00:nan",
        ] {
            assert_eq!(seconds(odd), None, "{odd}");
        }
    }

    #[test]
    fn every_address_of_this_pc_can_be_spoken_from() {
        for ip in addresses() {
            assert!(at_home(ip) && !ip.is_loopback(), "{ip}");
            assert!(std::net::TcpListener::bind((ip, 0)).is_ok(), "{ip}");
        }
    }

    #[test]
    fn only_the_home_is_spoken_to() {
        for near in [
            "192.168.1.9",
            "10.0.0.4",
            "172.20.1.1",
            "169.254.3.3",
            "127.0.0.1",
        ] {
            assert!(at_home(near.parse().unwrap()), "{near}");
        }
        for far in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "0.0.0.0",
            "239.255.255.250",
        ] {
            assert!(!at_home(far.parse().unwrap()), "{far}");
        }
        assert_eq!(facing(Ipv4Addr::LOCALHOST).unwrap(), Ipv4Addr::LOCALHOST);
    }

    #[test]
    fn a_devices_name_cannot_reorder_or_break_the_page() {
        assert_eq!(said(" Living\u{202e} room\n\u{7}TV ", 40), "Living roomTV");
        assert_eq!(said("aaaaaaaa", 3), "aaa");
    }
}
