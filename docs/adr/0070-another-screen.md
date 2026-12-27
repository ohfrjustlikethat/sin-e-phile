# 0070 — A film on another screen

- **Status:** Accepted 2026-12-27 (ADR-0040: decided and recorded, not waited on).
- **Date:** 2026-12-27
- **Phase:** 27

## Context

Phase 27 sends a film to a DLNA television or a Chromecast and drives it from here. SPEC.md asked for "transcoding
through FFmpeg". The app does not carry FFmpeg, 2.9 MB is left of the 200 MB an installed copy may take (D112), and
SETUP.md's FFmpeg is optional. The libmpv the app does carry has FFmpeg's encoders in it.

## Decision

1. **The shipped libmpv converts** (`crates/player/src/make.rs`): a second player with no window writes H.264 and AAC to
   a pipe, and the film's server passes it on as it is made. Nothing is written to the disk, a screen that reads slowly
   holds the conversion back, and closing the connection ends it. The encoder is the processor's (libx264): twice as fast as
   watching on two cores for 4K HDR, thirteen times on the development machine for 1080p, and the same picture on every PC.
2. **It is converted only for a reason that can be said** (`crates/cast/src/plan.rs`): its container, picture, sound, HDR,
   the sound or subtitles the person chose, or the screen having refused the file. The page shows the reason. Otherwise
   the file is sent byte for byte.
3. **A device is told what it can do by itself or by its model**: a DLNA television by its own list
   (`GetProtocolInfo`), a Chromecast by what Google publishes for its model. A device that refuses what it said it takes
   gets the converted film at once.
4. **One device, one server.** A film is served from the one address of this PC that faces the device, on a port of its
   own, at an address with a random token, to that device's address only. It ends with the casting. The player's own
   server stays on loopback.
5. **Only the home is spoken to**: private addresses, and a device's description must be on the device that answered.
6. **A Chromecast's certificate is not checked.** Each makes its own, signed by nobody this PC could ask; Google's proof
   of a genuine device needs its closed library. What travels there is the film's address, which only that device can use.
7. **While a film is on another screen, that screen's state takes the place of the player's** in the same event, and the
   same actions go to it. The scrub bar, keys, pad, skips, next episode and the saved place are the ones there are.
8. **A film from a web address is passed on by this PC**; the device is never given the address, which can be as private
   as a password. Live channels are not sent: their addresses are, and a screen would show them with no way to pause.
9. **Three names in `tools/guard/guard.py`**: UPnP's envelope and DIDL-Lite must carry three XML namespace names that look
   like web addresses (`XML_NAMES`). Exactly those three whole strings pass; any other address at those hosts is still
   refused, and both are vectors. They name a format; nothing is fetched from them.

## Options not taken

- **FFmpeg, fetched on request**: 30 to 100 MB more to do what is already here.
- **Google's own sender library**: Windows has none; its web one needs Chrome.
- **Converting everything**: simpler, but it costs a processor's evening and some of the picture for nothing.

## Consequences

- Windows' firewall asks the first time a device fetches from this PC. If it is refused, the device never asks, and the
  app says that this is what probably happened.
- A converted film has no whole length on the screen: going elsewhere in it starts a new conversion there, in about a
  second. Subtitles are drawn into it.
- Not tried on a real television or Chromecast yet: none is at hand. Both are played by made ones in the tests, over real
  sockets and TLS (E1 stays open for the author).
