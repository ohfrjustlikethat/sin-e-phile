# 0066 — How a channel is played, paused, recorded and kept

- **Status:** Accepted 2026-12-26 (ADR-0040: decided and recorded, not waited on).
- **Date:** 2026-12-26
- **Phase:** 25

## Context

A channel is not a file. It has no length and no end, it can stop at any moment without saying so, and the address it
plays from usually has the subscriber's name and password in it. libmpv plays it all the same, so the question was how
much of the rest mpv does. Measured with the pinned libmpv against a made-up channel on this PC, before anything was
built:

- mpv opens **every size** of an HLS channel before it shows the first, and cannot change from one to another as it
  plays: "adaptive" is not something it does.
- Pausing works for HLS and for a plain transport stream alike, as long as what comes is kept on the disk. mpv only ever
  adds to that file, and deletes it when the channel is left.
- `stream-record` in a player with no picture and no sound writes a file the library can read, for about 0.7% of one core.
- A channel that accepts the connection and then sends nothing is **waited for without end**; mpv's own time limit does
  not apply to it.
- mpv's error lines contain the whole address.

## Decision

1. **The app chooses the size** (`crates/live/src/quality.rs`). It reads the channel's list of sizes itself, gives mpv
   one, goes down a size when the line cannot carry it and it is about to run dry, and goes up only after measuring that
   the line can. Changing is seen as a short gap, so it is rare.
2. **Pausing and going back** use mpv's cache on the disk, in the app's own cache folder, for the channel being watched
   only, and bounded: past 12 GB, or with the disk nearly full, the channel is opened again at the present.
3. **A recording is a player of its own**, with no picture and no sound, from the same address. It goes on when the
   viewer changes channel. Where a service allows one stream at a time the app says so before it matters.
4. **The app gives up, not mpv**: ten seconds with no picture and the channel is marked, with the reason, and the viewer
   is still on the page or on the next channel.
5. **An address is a password.** Where every channel plays from is kept as one block wrapped for this Windows account
   (`secrets.rs`), and so is a source's own address when it has a sign-in in it. The log names a channel's host and
   nothing else; mpv's lines are cleaned before they are written.
6. **Playlists belong to the PC, favourites to the person**: a household has one subscription, and each profile has its
   own chosen channels and its own lately watched.

## Options not taken

- **Let mpv choose by `hls-bitrate`**: it still opens every size first, chooses once, and never changes its mind.
- **Our own HLS reader** feeding mpv: full control, and a second demuxer to maintain for sizes nobody would see change.
- **Recording by writing the watched channel's cache out**: stops when the viewer changes channel, which is the main
  thing a recording is for. It is still how "record this" gets the minutes already watched.
- **Wrapping each address by itself**: 5,000 calls to Windows for each reading of a list, instead of one.

## Consequences

- A copied data folder does not carry a subscription with it: on another PC a list with a sign-in is asked for again.
- The recording is of the size chosen when it began; it is not adaptive.
- mpv starts a paused channel's file again when the channel is reopened, so what was paused is lost when it is left.
