//! Appendix F, I51: the connection's health, for Downloads. What the engine can know on this machine, said plainly:
//! the port it listens on, how many DHT nodes it knows (how it finds peers without a tracker), whether any peer has
//! connected in (the only local sign that the port is reachable; asking an outside server would be telemetry), and the
//! adapter it is bound to, if one, and whether that adapter is up.

use serde::{Deserialize, Serialize};

/// What the engine knows about its connection now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    /// The port peers connect to; `None` if it is not listening.
    pub port: Option<u16>,
    /// DHT nodes known (IPv4 and IPv6); `None` with DHT off.
    pub dht_nodes: Option<usize>,
    /// Peers connected now.
    pub peers: u32,
    /// Of those, how many connected in.
    pub peers_in: u32,
    /// The adapter it is bound to (Settings), if one.
    pub adapter: Option<String>,
    /// Whether that adapter is present and has a routable address.
    pub adapter_up: bool,
}

/// How it reads, one line each, for the Downloads page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub port: String,
    pub peers: String,
    pub adapter: String,
    /// Whether anything is wrong enough to say first.
    pub trouble: bool,
}

/// Fewer DHT nodes than this, and finding peers is slow: the table is still filling, or something blocks UDP.
pub const FEW_NODES: usize = 20;

/// The health in words.
pub fn said(h: &Health) -> Said {
    let port = match (h.port, h.dht_nodes) {
        (None, _) => "Not listening for peers.".to_string(),
        (Some(p), None) => {
            format!("Listening on port {p}. DHT is off, so peers come from trackers only.")
        }
        (Some(p), Some(n)) if n < FEW_NODES => {
            format!("Listening on port {p}. {n} DHT nodes known: finding peers without a tracker is slow until there are more.")
        }
        (Some(p), Some(n)) => format!("Listening on port {p}. {n} DHT nodes known."),
    };
    let peers = match (h.peers, h.peers_in) {
        (0, _) => "No peers connected now.".to_string(),
        (n, 0) => format!(
            "{n} connected, none of them in: if none ever do, the port may not be reachable from outside (a router or firewall). Downloads still work, more slowly."
        ),
        (n, i) => format!("{n} connected, {i} of them in: the port is reachable."),
    };
    let adapter = match (&h.adapter, h.adapter_up) {
        (None, _) => "Any adapter (Settings, Downloads to bind one, such as a VPN's).".to_string(),
        (Some(a), true) => format!("Bound to {a}."),
        (Some(a), false) => {
            format!("Bound to {a}, which is not connected: nothing downloads until it is.")
        }
    };
    let trouble = h.port.is_none() || (h.adapter.is_some() && !h.adapter_up);
    Said {
        port,
        peers,
        adapter,
        trouble,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy() -> Health {
        Health {
            port: Some(51_413),
            dht_nodes: Some(240),
            peers: 12,
            peers_in: 3,
            adapter: None,
            adapter_up: false,
        }
    }

    #[test]
    fn a_healthy_connection_says_so() {
        let s = said(&healthy());
        assert_eq!(s.port, "Listening on port 51413. 240 DHT nodes known.");
        assert_eq!(
            s.peers,
            "12 connected, 3 of them in: the port is reachable."
        );
        assert!(s.adapter.starts_with("Any adapter"));
        assert!(!s.trouble);
    }

    #[test]
    fn no_peer_in_is_a_question_not_a_verdict() {
        let s = said(&Health {
            peers_in: 0,
            ..healthy()
        });
        assert!(s.peers.contains("may not be reachable"), "{}", s.peers);
        assert!(!s.trouble, "downloads still work");
        assert_eq!(
            said(&Health {
                peers: 0,
                peers_in: 0,
                ..healthy()
            })
            .peers,
            "No peers connected now."
        );
    }

    #[test]
    fn few_nodes_dht_off_and_no_port_are_said() {
        assert!(said(&Health {
            dht_nodes: Some(3),
            ..healthy()
        })
        .port
        .contains("slow"));
        assert!(said(&Health {
            dht_nodes: None,
            ..healthy()
        })
        .port
        .contains("trackers only"));
        let s = said(&Health {
            port: None,
            ..healthy()
        });
        assert_eq!(s.port, "Not listening for peers.");
        assert!(s.trouble);
    }

    #[test]
    fn a_bound_adapter_that_is_down_is_trouble() {
        let vpn = Some("VPN".to_string());
        assert_eq!(
            said(&Health {
                adapter: vpn.clone(),
                adapter_up: true,
                ..healthy()
            })
            .adapter,
            "Bound to VPN."
        );
        let s = said(&Health {
            adapter: vpn,
            adapter_up: false,
            ..healthy()
        });
        assert!(s.adapter.contains("not connected"));
        assert!(s.trouble);
    }
}
