//! The code that lets a friend in: where this room is, and the secret that opens it. There is no list of rooms
//! anywhere and nobody to look one up with, so the code has to say everything.
//!
//! **It is as private as a house key.** It holds the home's own internet address, and whoever has it can come in while
//! the room is open. A new room has a new one, and closing the room ends it.

use std::net::{Ipv4Addr, SocketAddrV4};

use sha2::{Digest, Sha256};

/// Without the letters that are read as numbers.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const VERSION: u8 = 1;
/// The longest relay address a code carries.
const MAX_RELAY: usize = 80;

#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    /// Eighty bits: a stranger who meets the door cannot guess it, and one who recorded a visit cannot either.
    pub secret: [u8; 10],
    /// At home: a friend on the same network.
    pub near: Option<SocketAddrV4>,
    /// From outside, through the router.
    pub far: Option<SocketAddrV4>,
    /// A relay of the host's own, `name:port`.
    pub relay: Option<String>,
}

impl std::fmt::Debug for Invite {
    /// Never its secret or its addresses: this is what a log would show.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let has = (
            self.near.is_some(),
            self.far.is_some(),
            self.relay.is_some(),
        );
        write!(f, "Invite(near, far, relay: {has:?})")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BadCode {
    #[error("That is not a room's code.")]
    NotOne,
    #[error("A letter of the code is wrong or missing. Copy the whole of it.")]
    Mistyped,
    #[error("That code is from a newer sin-e-phile. Update this one to use it.")]
    Newer,
}

impl Invite {
    pub fn new() -> Self {
        Self {
            secret: rand::random(),
            near: None,
            far: None,
            relay: None,
        }
    }

    /// In groups of four, to be read aloud if it must be.
    pub fn written(&self) -> String {
        let mut b = vec![VERSION << 4];
        b.extend(self.secret);
        for (bit, at) in [(1, self.near), (2, self.far)] {
            if let Some(at) = at {
                b[0] |= bit;
                b.extend(at.ip().octets());
                b.extend(at.port().to_be_bytes());
            }
        }
        if let Some(relay) = self.relay.as_deref().filter(|r| r.len() <= MAX_RELAY) {
            b[0] |= 4;
            b.push(relay.len() as u8);
            b.extend(relay.as_bytes());
        }
        b.extend(check(&b));
        let mut out = String::new();
        let (mut held, mut bits) = (0u32, 0);
        let mut put = |five: u32| {
            if out.len() % 5 == 4 {
                out.push('-');
            }
            out.push(LETTERS[five as usize & 31] as char);
        };
        for byte in b {
            (held, bits) = (held << 8 | u32::from(byte), bits + 8);
            while bits >= 5 {
                bits -= 5;
                put(held >> bits);
            }
        }
        if bits > 0 {
            put(held << (5 - bits));
        }
        out
    }

    /// Read back, however it was typed: any case, any spacing, O for 0 and I or L for 1.
    pub fn read(typed: &str) -> Result<Self, BadCode> {
        let mut b = Vec::new();
        let (mut held, mut bits) = (0u32, 0);
        for c in typed.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let five = LETTERS.iter().position(|l| *l as char == c);
            let five = five.ok_or(BadCode::NotOne)? as u32;
            (held, bits) = ((held << 5 | five) & 0xFFFF, bits + 5);
            if bits >= 8 {
                bits -= 8;
                b.push((held >> bits) as u8);
            }
            if b.len() > 200 {
                return Err(BadCode::NotOne);
            }
        }
        if b.len() < 13 {
            return Err(if b.is_empty() {
                BadCode::NotOne
            } else {
                BadCode::Mistyped
            });
        }
        let (body, sum) = b.split_at(b.len() - 2);
        if check(body) != sum {
            return Err(BadCode::Mistyped);
        }
        if body[0] >> 4 != VERSION {
            return Err(BadCode::Newer);
        }
        Self::parts(body).ok_or(BadCode::Mistyped)
    }

    fn parts(body: &[u8]) -> Option<Self> {
        let (flags, mut rest) = (body[0], body.get(1..)?);
        let mut take = |n: usize| -> Option<&[u8]> {
            let (one, after) = (rest.get(..n)?, rest.get(n..)?);
            rest = after;
            Some(one)
        };
        let secret = take(10)?.try_into().ok()?;
        let mut address = |bit: u8| -> Option<Option<SocketAddrV4>> {
            if flags & bit == 0 {
                return Some(None);
            }
            let b = take(6)?;
            let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
            Some(Some(SocketAddrV4::new(
                ip,
                u16::from_be_bytes([b[4], b[5]]),
            )))
        };
        let (near, far) = (address(1)?, address(2)?);
        let relay = match flags & 4 {
            0 => None,
            _ => {
                let len = usize::from(take(1)?[0]);
                let r = std::str::from_utf8(take(len)?).ok()?;
                Some(relay(r)?)
            }
        };
        rest.is_empty().then_some(Self {
            secret,
            near,
            far,
            relay,
        })
    }

    /// What a relay is told instead of the secret: enough to bring two people together, and nothing to read them by.
    pub(crate) fn meeting(&self) -> [u8; 32] {
        self.derive(b"sin-e-phile together 1: where to meet")
    }

    /// The key the two ends talk under.
    pub(crate) fn key(&self) -> [u8; 32] {
        self.derive(b"sin-e-phile together 1: how to talk")
    }

    fn derive(&self, what: &[u8]) -> [u8; 32] {
        Sha256::new()
            .chain_update(what)
            .chain_update(self.secret)
            .finalize()
            .into()
    }
}

impl Default for Invite {
    fn default() -> Self {
        Self::new()
    }
}

/// A relay's address as a person may write it: a name or an IPv4 address, and a port.
pub fn relay(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let (name, port) = raw.rsplit_once(':')?;
    let ok = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    let port: u16 = port.parse().ok()?;
    let good = !name.is_empty() && raw.len() <= MAX_RELAY && name.chars().all(ok) && port != 0;
    good.then(|| raw.to_ascii_lowercase())
}

fn check(b: &[u8]) -> [u8; 2] {
    let sum = Sha256::digest(b);
    [sum[0], sum[1]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Invite {
        Invite {
            near: Some("192.168.1.4:51000".parse().unwrap()),
            far: Some("203.0.113.9:51000".parse().unwrap()),
            relay: Some("relay.example:4433".into()),
            ..Invite::new()
        }
    }

    #[test]
    fn a_code_says_everything_and_is_read_however_it_is_typed() {
        for i in [
            full(),
            Invite {
                relay: None,
                ..full()
            },
            Invite {
                relay: None,
                far: None,
                ..full()
            },
            Invite::new(),
        ] {
            let w = i.written();
            assert!(Invite::read(&w).unwrap() == i, "{w}");
            assert!(w.split('-').all(|g| (1..=4).contains(&g.len())), "{w}");
            let odd = w
                .to_lowercase()
                .replace('-', " ")
                .replace('0', "o")
                .replace('1', "l");
            assert!(Invite::read(&format!("  {odd}\n")).unwrap() == i, "{odd}");
        }
        let short = Invite {
            relay: None,
            ..full()
        }
        .written();
        assert_eq!(short.replace('-', "").len(), 40, "{short}");
    }

    #[test]
    fn a_wrong_letter_is_caught_before_anybody_is_called() {
        let w = full().written().replace('-', "");
        let mut caught = 0;
        for i in 0..w.len() {
            let mut c: Vec<char> = w.chars().collect();
            c[i] = if c[i] == 'A' { 'B' } else { 'A' };
            // The last letter's spare bits hold nothing.
            caught += usize::from(Invite::read(&c.iter().collect::<String>()).is_err());
        }
        assert!(caught >= w.len() - 1, "{caught} of {}", w.len());
        assert_eq!(
            Invite::read(&w[..w.len() - 4]).unwrap_err(),
            BadCode::Mistyped
        );
        assert_eq!(Invite::read("").unwrap_err(), BadCode::NotOne);
        assert_eq!(Invite::read("hello, friend!").unwrap_err(), BadCode::NotOne);
        assert_eq!(
            Invite::read(&"A".repeat(5000)).unwrap_err(),
            BadCode::NotOne
        );
    }

    #[test]
    fn a_log_never_shows_a_code() {
        let i = full();
        let shown = format!("{i:?}");
        assert!(
            !shown.contains("203") && !shown.contains(&format!("{:?}", i.secret)),
            "{shown}"
        );
        assert_ne!(i.meeting(), i.key());
    }

    #[test]
    fn a_relays_address_is_a_name_and_a_port() {
        assert_eq!(
            relay(" Relay.Example:4433 ").as_deref(),
            Some("relay.example:4433")
        );
        for odd in [
            "",
            "relay.example",
            "relay.example:0",
            ":44",
            "a b:44",
            "http://relay.example:44",
            "a/b:44",
        ] {
            assert_eq!(relay(odd), None, "{odd}");
        }
    }
}
