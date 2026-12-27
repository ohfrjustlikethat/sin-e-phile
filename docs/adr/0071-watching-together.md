# 0071 — Watching together, with no server

- **Status:** Accepted 2026-12-27 (ADR-0040: decided and recorded, not waited on).
- **Date:** 2026-12-27
- **Phase:** 27

## Context

Two people with the same film want to see it at the same moment, from two homes, with no account and no server anyone has
to run. SPEC.md named a WebRTC data channel with public signalling, or a small relay. WebRTC in Rust adds megabytes the
installer does not have (D112), and needs a signalling server and an address server run by somebody else.

## Decision

1. **A room is a door on the host's PC.** The code holds a secret, the host's address at home, its address outside, and a
   relay if one is set. A friend's app tries them in that order.
2. **The router is asked to open the door** (UPnP, `crates/cast/src/router.rs`), for four hours at a time, and to close it
   with the room. When it will not, or the provider shares one address between homes, the app says so and says what would
   help: a relay.
3. **A relay is one small program anybody can run** (`sinephile-relay`): it joins two connections that say the same word
   and passes on bytes it cannot read. The app names none and needs none.
4. **Everything said is sealed** with the code's secret (Noise, `NNpsk0`): whoever does not have the code hears nothing
   and gets no answer, and neither does the relay.
5. **Nothing of the film is sent.** Each plays their own copy. A room says which film it is (its IMDb id and episode, its
   name and length), so a friend's app can offer it, and warns when the two lengths differ.
6. **The host's place is the room's.** The clocks are compared as NTP does; a follower who is a little out plays up to 6 %
   faster or slower with the pitch kept, and jumps when more than 0.45 s out. Anyone's pause, play or skip is the room's.
   When somebody's film is still loading, everyone waits for up to 45 seconds.
7. **A friend who loses the line is waited for** without stopping the film: their app calls again for a minute. When the
   host leaves, the film goes on alone and the room says why it is over.
8. At most eight people, 300 letters a line, and a name the person chose. Nothing said is kept.

## Options not taken

- **WebRTC**: size, and servers of somebody else's in the middle.
- **A public relay of our own**: the app has no server, ever (SPEC.md 2.7).
- **Sending the film to the friend**: that is distributing it.

## Consequences

- Behind a provider's shared address, with no relay and no IPv6, two homes cannot meet. This is said, not hidden.
- The code is the key: whoever has it can come in while the room is open. A new room has a new one.
- A film on another screen cannot be kept in step to half a second (a television tells its place to the second), so a room
  and casting exclude each other.
