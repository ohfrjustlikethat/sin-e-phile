//! Asking the house's router to let one visitor in: a port of the outside, led to a port of this PC (UPnP's
//! `WANIPConnection`). For a friend coming to a room (`sinephile_together`), and closed when the room is.
//!
//! Nothing is opened that a person did not ask for, and it is opened for a few hours at a time: a PC that is switched
//! off in the middle leaves nothing behind for long.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use url::Url;

use crate::soap::{call, read, service};
use crate::xml::first;
use crate::{addresses, facing, ssdp};

const SERVICES: [&str; 2] = [
    "urn:schemas-upnp-org:service:WANIPConnection:1",
    "urn:schemas-upnp-org:service:WANPPPConnection:1",
];
/// Longer than an evening. [`Opening::renew`] keeps one open that goes on.
const LEASE: &str = "14400";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Shut {
    #[error("Your router does not open doors by itself (UPnP is off), so a friend outside your home cannot reach you without a relay.")]
    NoRouter,
    #[error("Your internet provider shares one address between homes, so a friend outside yours cannot reach you without a relay.")]
    Shared,
    #[error("Your router would not open a door, so a friend outside your home cannot reach you without a relay.")]
    Refused,
}

/// A door in the router, open until [`Opening::close`].
#[derive(Debug, Clone)]
pub struct Opening {
    control: Url,
    service: &'static str,
    inside: SocketAddrV4,
    /// Where a friend knocks.
    pub outside: SocketAddrV4,
}

/// Open a door to `port` of this PC.
pub async fn open(port: u16) -> Result<Opening, Shut> {
    open_at(port, &addresses(), None).await
}

/// The same, asking `whom` (a test's router answers on loopback).
pub async fn open_at(
    port: u16,
    from: &[Ipv4Addr],
    whom: Option<SocketAddr>,
) -> Result<Opening, Shut> {
    let mut shut = Shut::NoRouter;
    for place in ssdp::gateways(from, whom, Duration::from_secs(2)).await {
        let Some(l) = read(&place).await else {
            continue;
        };
        for name in SERVICES {
            let Some(control) = service(&place, &l, name) else {
                continue;
            };
            match door(control, name, port).await {
                Ok(opening) => return Ok(opening),
                Err(why) => shut = why,
            }
        }
    }
    Err(shut)
}

async fn door(control: Url, service: &'static str, port: u16) -> Result<Opening, Shut> {
    let router = control.host_str().and_then(|h| h.parse().ok());
    let here = router.and_then(|r| facing(r).ok()).ok_or(Shut::NoRouter)?;
    let said = call(&control, service, "GetExternalIPAddress", &[]).await;
    let said = said.map_err(|_| Shut::Refused)?;
    let address: Ipv4Addr = first(&said, "NewExternalIPAddress")
        .and_then(|a| a.parse().ok())
        .ok_or(Shut::Refused)?;
    if !from_outside(address) {
        return Err(Shut::Shared);
    }
    // The same number outside, and another when somebody has it.
    for outside in [port, port ^ 0x0101, port ^ 0x0202] {
        let opening = Opening {
            control: control.clone(),
            service,
            inside: SocketAddrV4::new(here, port),
            outside: SocketAddrV4::new(address, outside.max(1024)),
        };
        if opening.renew().await {
            return Ok(opening);
        }
    }
    Err(Shut::Refused)
}

/// Whether an address is one the outside knows. A router behind another router, or a provider's own, has one that is not.
fn from_outside(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    let shared = a == 100 && (64..128).contains(&b);
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || shared)
}

impl Opening {
    /// Keep it open, or open it.
    pub async fn renew(&self) -> bool {
        // Some routers open only for good: it is closed with the room all the same.
        for lease in [LEASE, "0"] {
            let (out, port) = (
                self.outside.port().to_string(),
                self.inside.port().to_string(),
            );
            let to = self.inside.ip().to_string();
            let with = [
                ("NewRemoteHost", ""),
                ("NewExternalPort", out.as_str()),
                ("NewProtocol", "TCP"),
                ("NewInternalPort", port.as_str()),
                ("NewInternalClient", to.as_str()),
                ("NewEnabled", "1"),
                ("NewPortMappingDescription", "sin-e-phile"),
                ("NewLeaseDuration", lease),
            ];
            if call(&self.control, self.service, "AddPortMapping", &with)
                .await
                .is_ok()
            {
                return true;
            }
        }
        false
    }

    pub async fn close(&self) {
        let port = self.outside.port().to_string();
        let with = [
            ("NewRemoteHost", ""),
            ("NewExternalPort", port.as_str()),
            ("NewProtocol", "TCP"),
        ];
        if call(&self.control, self.service, "DeletePortMapping", &with)
            .await
            .is_err()
        {
            tracing::info!("the router kept its door: it closes by itself in a few hours");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_the_outside_does_not_know_is_told_apart() {
        for shared in [
            "192.168.0.2",
            "10.1.1.1",
            "100.64.0.9",
            "100.127.3.3",
            "0.0.0.0",
            "127.0.0.1",
        ] {
            assert!(!from_outside(shared.parse().unwrap()), "{shared}");
        }
        for known in ["203.0.113.9", "100.63.0.1", "100.128.0.1", "8.8.8.8"] {
            assert!(from_outside(known.parse().unwrap()), "{known}");
        }
    }
}
