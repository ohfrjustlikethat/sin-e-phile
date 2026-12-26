# Phase 25 — learning notes

## 1. What we built

- **Reading what a television service sends** (25.0, `crates/live`): lists of channels, sign-ins, and guides of several
  hundred megabytes, read as they come.
- **A channel in the player** (25.0): the app chooses the picture's size, keeps what comes on the disk so that it can be
  paused, and gives up after ten seconds instead of waiting for ever.
- **Recordings** (25.0, 25.1): a second player with no picture, a PC that wakes for them, files the library knows.
- **The Live page** (25.2): five thousand channels as a list and as a guide, walked by mouse, keyboard or pad.
- **The channel player** (25.2): channel up and down, numbers, the list over the picture. It shares the picture's
  handling with the film player (`src/features/player/shell.ts`).

## 2. Why

- **No service is built in.** The free ones' terms forbid it, and naming one would break the project's first rule.
- **An address is a password.** Services write the sign-in into every address, so addresses are encrypted on the disk,
  never given to the page, and cut to the host in the log.
- **mpv was measured before anything was designed.** It opens every size of a channel, never changes between them, and
  waits for a silent server without end. Three of the design's six decisions come from that afternoon.
- **A live stream breaks differently from a file.** A file that stops is still there to be read again. A channel that
  stops may be a slow line, a dead server or a pause in the broadcast, and all three look alike: nothing comes. Only
  time tells them apart, so every rule in `watch.rs` is a number of seconds.
- **The rules are functions, the player is not.** `watch.rs` is told what is seen and says what to do, so a frozen
  channel is tested in a millisecond instead of twelve seconds.
- **Driving the finished pages with a pad found what the unit tests had not**: a key lost after the pad was used, TV mode
  dropped by B, focus gone after leaving a channel, and Back from Downloads forgetting the film.

## 3. New concepts

- **HLS: a list of small files that keeps growing; a master list of sizes** — `crates/live/src/quality.rs:29`.
- **Adaptive bitrate: choose by the line, change rarely, remember what failed** — `crates/live/src/quality.rs:142`.
- **XMLTV, and reading XML as a stream of events instead of a tree** — `crates/live/src/xmltv.rs:63`.
- **A state machine fed with observations (`Seen` in, `Do` out)** — `crates/live/src/watch.rs:135`.
- **Matching names that two parties wrote differently (normalise, then compare)** — `crates/live/src/names.rs`.
- **A format nobody wrote down: be lenient in what you read** — `crates/live/src/m3u.rs`.
- **Keeping secrets out of logs by cutting them at one place** — `crates/player/src/quiet.rs:6`.
- **A trait so that recording can be tested without a player** — `crates/live/src/desk.rs`.
- **A timer that wakes a sleeping PC, and a request to stay awake** — `crates/desktop/src/win.rs`.
- **`Send` and `Sync`: why a future on another thread must own what it uses** — `crates/live/src/check.rs`.
- **Windowing in two directions: only what is on the screen is in the page** — `src/features/live/windowing.ts:9`,
  `src/features/live/guide.ts`.
- **A ref for what an effect must not read late (two quick steps)** — `src/features/live/GuideGrid.tsx`.
- **An event listener put back during its own event is not called for it** — `src/features/player/shell.ts`.
- **`isTrusted`: a real key and one a script made** — `src/lib/gamepad.ts`.
- **`CSS zoom`, and why page and screen pixels must not be mixed** — `src/features/live/windowing.ts`.

## 4. The five questions

1. A channel sends nothing for five seconds. Name three things that could be wrong, and say what the app does at 5, 12
   and 60 seconds, and why it does not act sooner.
2. The guide of 5,000 channels is about 200 MB of XML. Why does reading it not take 200 MB of memory?
3. Why does "too many streams" not mark a channel as dead, when a refusal does?
4. Down in the guide does not go to the box right below. Where does it go instead, and what would go wrong with the
   nearest box?
5. A recording goes on when you change channel. What would have to be different in the design if it were written from
   the picture you are watching?
