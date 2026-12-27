# Phase 27 — learning notes

## 1. What we built

- **A film on a television or a Chromecast** (27.0, 27.1, `crates/cast`): found on the home network, sent from this PC to that
  one device, and driven from here with the player's own controls.
- **A converter made of what was already there** (`crates/player/src/make.rs`): the shipped libmpv writes what a screen can
  play into a pipe, as it is watched, and only when the file cannot go as it is.
- **A room for two to eight** (27.2, `crates/together`): each with their own copy, kept within a few hundredths of a second, by a
  code, with no server; and a relay of 300 lines for the homes that cannot reach each other.
- **All of it in the app** (27.3): "Play on" and "Watch together" in the player and on a title's page, by mouse, keyboard and pad.

## 2. Why

- **Why two protocols and one interface.** A television is asked in XML once a second where it is; a Chromecast says so by
  itself over an encrypted line. The app wants neither: it wants "pause" and "where is it". So each protocol is behind the same
  small set of verbs, and what is behind them can be tried with a made-up device over real sockets.
- **Why the film is not converted unless it must be.** Sent as it is, it costs nothing, looks as it was made, and can be sought in
  because its length is known. Converted, it costs a processor or a graphics card all evening and has no end to seek to.
  Remuxing (the same streams in another container) sits between the two; here it is not offered, because the player's encoder
  always encodes, and the files that would gain are few on screens that open Matroska.
- **Why one player leads.** If two players each corrected towards the other they would chase each other. With one true place
  there is nothing to agree about: a follower measures how far it is off, and only it moves.
- **Why the clocks are compared and not set.** Two PCs disagree by seconds. A question carries when it was asked, the answer what
  time it was there; half of the round trip is the best guess of how old the answer is, and it can be wrong by at most
  that half. So the quickest answer is the truest, and the others are thrown away.
- **Why the speed and not a jump.** A jump is seen and heard. Six per cent faster with the pitch kept is not, and it makes up a
  fifth of a second in about three.
- **Why the code is a key.** Both sides know a secret nobody in between knows, so the two can agree keys and prove who they are in
  one exchange, with no certificate, account or list of rooms. Whoever has no code gets no answer at all.
- **Why the player is read and not the buttons.** A pause can come from the keyboard, a headset, the pad or Windows. What they
  have in common is that the player is then paused. The price is telling a person's doing from the app's own: every order is
  remembered until it is seen to have happened, and the hardest bug of the phase was a slow film doing late what it was told.

## 3. New concepts

- **Multicast: one question to everybody on a network (SSDP, mDNS)** — `crates/cast/src/ssdp.rs:79`, `mdns.rs:41`.
- **SOAP: a function call as an XML document** — `crates/cast/src/soap.rs`.
- **Protocol Buffers by hand: a varint, seven bits at a time** — `crates/cast/src/chromecast.rs:45`.
- **TLS with a certificate nobody vouches for, and what is lost by it** — `crates/cast/src/chromecast.rs:116`.
- **Named pipes, and back-pressure: a full pipe holds the writer** — `crates/player/src/make.rs:142`.
- **Implementing `AsyncRead`: `Pin`, `Context`, `Poll`** — `crates/player/src/make.rs:142`.
- **Tone mapping: a brighter picture fitted to an ordinary screen** — `crates/player/src/make.rs:128`.
- **The Noise protocol, and a pre-shared key** — `crates/together/src/link.rs:17`.
- **Clock offset from a round trip, as NTP does it** — `crates/together/src/clock.rs:15`.
- **Hysteresis: starting at 0.08 and stopping at 0.03, so it does not flutter** — `crates/together/src/step.rs:245`.
- **Rules with no clock of their own, so ninety minutes are tested in a second** — `crates/together/src/step.rs:187`.
- **`tokio::select!`: whichever happens first** — `crates/together/src/room.rs:294`.
- **`watch` channels: only the newest value matters** — `crates/together/src/room.rs:228`.
- **`Drop` as a promise: what is counted is given back however it ends** — `crates/together/src/relay.rs:57`.
- **A database with one writer at a time, and what that does to somebody who waits** — `crates/persistence/src/db.rs:240`.
- **A C callback written in Rust: `unsafe extern "C" fn`** — `crates/persistence/src/db.rs:77`.
- **Doing the slow part before taking the lock, made hard to get wrong by a type** — `crates/catalogue/src/job.rs:161`.
- **UPnP port mapping: asking the router to let one port through** — `crates/cast/src/router.rs:91`.
- **A React effect must not return a promise by accident** — `src/features/together/RoomPanel.tsx:265`.

## 4. The five questions

1. You send an MKV with H.265 in 10 bits and Dolby Digital sound to a DLNA television that lists `video/x-mkv`, and then to an
   ordinary Chromecast. What happens to the file each time, and why?
2. A follower asks the time at 100.0 by its own clock. The answer, "5,000.3", comes at 100.4. What time is it at the host's now, and
   by how much can that be wrong?
3. Your friend's copy is 0.2 s behind yours, and later 2 s behind. What does their app do each time, and why not the same thing?
4. Somebody listens on the relay all evening. What do they learn, what not, and what stops them from joining?
5. Why does the app look at the player to see that you paused, instead of listening to the pause button? What goes wrong that way
   when a film takes a long time to load, and how is it told apart?
