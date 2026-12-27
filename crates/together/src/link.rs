//! One private line between two people: Noise's handshake over TCP, opened by the room's code and nothing else.
//!
//! Whoever does not have the code is hung up on without a word, and whoever is in the middle (a relay, a router) sees
//! how much is said and when, and not what. The keys are made for this one line and forgotten with it.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use serde::{de::DeserializeOwned, Serialize};
use snow::StatelessTransportState;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;
use tokio::time::timeout;

const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_SHA256";
/// The longest thing anybody says, in bytes.
const MAX_WORD: usize = 8 * 1024;
/// What sealing adds.
const SEAL: usize = 16;
const TO_AGREE: Duration = Duration::from_secs(5);

pub struct Ear {
    from: OwnedReadHalf,
    keys: Arc<StatelessTransportState>,
    count: u64,
}

pub struct Mouth {
    to: OwnedWriteHalf,
    keys: Arc<StatelessTransportState>,
    count: u64,
}

/// Agree on keys with whoever is at the other end. `calling`: this end opened the line.
pub async fn agree(socket: TcpStream, key: &[u8; 32], calling: bool) -> io::Result<(Ear, Mouth)> {
    timeout(TO_AGREE, shake(socket, key, calling))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

async fn shake(mut socket: TcpStream, key: &[u8; 32], calling: bool) -> io::Result<(Ear, Mouth)> {
    socket.set_nodelay(true)?;
    let builder = snow::Builder::new(PATTERN.parse().map_err(odd)?)
        .psk(0, key)
        .map_err(odd)?;
    let mut state = match calling {
        true => builder.build_initiator(),
        false => builder.build_responder(),
    }
    .map_err(odd)?;
    let (mut out, mut said) = ([0u8; 256], [0u8; 256]);
    for ours in [calling, !calling] {
        if ours {
            let n = state.write_message(&[], &mut out).map_err(odd)?;
            socket.write_u16(n as u16).await?;
            socket.write_all(&out[..n]).await?;
        } else {
            let n = usize::from(socket.read_u16().await?);
            let heard = said.get_mut(..n).ok_or_else(|| odd("not a greeting"))?;
            socket.read_exact(heard).await?;
            state.read_message(heard, &mut out).map_err(odd)?;
        }
    }
    let keys = Arc::new(state.into_stateless_transport_mode().map_err(odd)?);
    let (from, to) = socket.into_split();
    let ear = Ear {
        from,
        keys: keys.clone(),
        count: 0,
    };
    Ok((ear, Mouth { to, keys, count: 0 }))
}

fn odd(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

impl Mouth {
    pub async fn say(&mut self, word: &impl Serialize) -> io::Result<()> {
        let text = serde_json::to_vec(word)?;
        if text.len() > MAX_WORD {
            return Err(odd("too much at once"));
        }
        let mut sealed = vec![0u8; 2 + text.len() + SEAL];
        let n = self
            .keys
            .write_message(self.count, &text, &mut sealed[2..])
            .map_err(odd)?;
        self.count += 1;
        sealed[..2].copy_from_slice(&(n as u16).to_be_bytes());
        self.to.write_all(&sealed[..2 + n]).await
    }
}

impl Ear {
    /// The next thing said. A word this version does not know is `Ok(None)`: a newer friend may have more to say.
    pub async fn hear<T: DeserializeOwned>(&mut self) -> io::Result<Option<T>> {
        let n = usize::from(self.from.read_u16().await?);
        if !(SEAL..=MAX_WORD + SEAL).contains(&n) {
            return Err(odd("too much at once"));
        }
        let mut sealed = vec![0u8; n];
        self.from.read_exact(&mut sealed).await?;
        let mut text = vec![0u8; n];
        let long = self
            .keys
            .read_message(self.count, &sealed, &mut text)
            .map_err(odd)?;
        self.count += 1;
        Ok(serde_json::from_slice(&text[..long]).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    async fn line(
        a: [u8; 32],
        b: [u8; 32],
    ) -> (io::Result<(Ear, Mouth)>, io::Result<(Ear, Mouth)>) {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let there = TcpStream::connect(door.local_addr().unwrap())
            .await
            .unwrap();
        let (here, _) = door.accept().await.unwrap();
        tokio::join!(agree(there, &a, true), agree(here, &b, false))
    }

    #[tokio::test]
    async fn two_with_the_same_code_talk_and_nobody_else_does() {
        let (a, b) = line([7; 32], [7; 32]).await;
        let ((mut a_ear, mut a_mouth), (mut b_ear, mut b_mouth)) = (a.unwrap(), b.unwrap());
        for i in 0..3 {
            a_mouth.say(&format!("hello {i}")).await.unwrap();
            assert_eq!(
                b_ear.hear::<String>().await.unwrap(),
                Some(format!("hello {i}"))
            );
        }
        b_mouth.say(&vec![1, 2]).await.unwrap();
        assert_eq!(
            a_ear.hear::<String>().await.unwrap(),
            None,
            "said in words this end does not know"
        );
        b_mouth.say(&"and on").await.unwrap();
        assert_eq!(
            a_ear.hear::<String>().await.unwrap().as_deref(),
            Some("and on")
        );
        assert!(b_mouth.say(&"x".repeat(MAX_WORD)).await.is_err());

        let (a, b) = line([7; 32], [8; 32]).await;
        assert!(a.is_err() && b.is_err(), "a wrong code");
    }

    #[tokio::test]
    async fn what_is_changed_on_the_way_is_refused_and_what_is_read_there_says_nothing() {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut there = TcpStream::connect(door.local_addr().unwrap())
            .await
            .unwrap();
        let (here, _) = door.accept().await.unwrap();
        // This end's part of the handshake by hand, so that the bytes on the wire are seen.
        let theirs = tokio::spawn(async move { agree(here, &[7; 32], false).await.unwrap() });
        let mut state = snow::Builder::new(PATTERN.parse().unwrap())
            .psk(0, &[7; 32])
            .unwrap()
            .build_initiator()
            .unwrap();
        let (mut out, mut heard) = ([0u8; 256], [0u8; 256]);
        let n = state.write_message(&[], &mut out).unwrap();
        there.write_u16(n as u16).await.unwrap();
        there.write_all(&out[..n]).await.unwrap();
        let n = usize::from(there.read_u16().await.unwrap());
        there.read_exact(&mut heard[..n]).await.unwrap();
        state.read_message(&heard[..n], &mut out).unwrap();
        let keys = state.into_stateless_transport_mode().unwrap();
        let (mut ear, mut mouth) = theirs.await.unwrap();
        mouth.say(&"what a film").await.unwrap();
        let n = usize::from(there.read_u16().await.unwrap());
        let mut wire = vec![0u8; n];
        there.read_exact(&mut wire).await.unwrap();
        assert!(!wire.windows(4).any(|w| w == b"film"));
        let n = keys.write_message(0, b"\"mine\"", &mut out).unwrap();
        // One that claims to be longer than anything anybody says is not waited for either.
        let (long, mut other) = line([7; 32], [7; 32]).await;
        let (_ear, mut raw) = long.unwrap();
        raw.to.write_u16(60_000).await.unwrap();
        let hung_up = timeout(
            Duration::from_secs(2),
            other.as_mut().unwrap().0.hear::<String>(),
        );
        assert!(hung_up.await.expect("still listening").is_err());
        out[3] ^= 1;
        there.write_u16(n as u16).await.unwrap();
        there.write_all(&out[..n]).await.unwrap();
        assert!(ear.hear::<String>().await.is_err());
    }
}
