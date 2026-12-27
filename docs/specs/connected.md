# Another screen, and a friend (Phase 27, ADR-0070, ADR-0071)

Two features that share nothing but the network: a film played on a television or a Chromecast with this PC as the remote,
and a film watched with a friend, each with their own copy. Why it is built this way: the two ADRs. The numbers:
docs/eval-results.md, Phase 27.

## 1. A film on another screen (`crates/cast`, `src-tauri/src/commands/cast.rs`)

**Found.** "Play on" in the player asks everyone on the home network, for 2.5 seconds: DLNA televisions by SSDP (`ssdp.rs`),
Chromecasts by multicast DNS (`mdns.rs`). Nothing is asked before that. A device's addresses must be private and its own.

**Sent** by a server of its own (`serve.rs`), on the one address of this PC that faces the device, at an address with a random
token, to that device's address only, and gone with the casting. A film from the web or a torrent passes through this PC;
the device never learns where it came from.

**Driven** by one interface (`Remote`) over two protocols: SOAP to a television's AVTransport, asked once a second where it is
(`dlna.rs`); CASTV2, protobuf over TLS, to a Chromecast (`chromecast.rs`). `stage.rs` is what the app holds: the same buttons
and one answer to "where is it", whichever kind it is. That answer takes the player's place in the `player-state` event, so
the scrub bar, keys, pad, skips, chapters, next episode and saved place are the ones there are.

**When it is over**, here or there: the film waits here, paused, at the place it had there, and a line says why ("It was
stopped on Sitting room. It waits here.", "Kitchen is not answering").

### What is converted, and when (E2)

`plan.rs` decides, once, before anything is sent. **The file goes as it is, byte for byte, unless one of these is true**, and
the page says which:

| Reason shown after "Converted as you watch, because" | Television (DLNA) | Chromecast |
|---|---|---|
| this screen does not open this kind of file | the kind is not in the list the television gives | not MP4 or WebM |
| this screen does not play this kind of video | not H.264, H.265, MPEG-2, MPEG-4, VP9 or AV1 | not H.264 or VP8; H.265 and VP9 only on a 4K model |
| … video with this many colours | H.264 above 8 bits | the same |
| the picture is larger than this screen takes | never | H.264 or VP8 above 1080 lines on a model that is not 4K |
| … this kind of sound | not AAC, MP3, MP2 or Dolby Digital (Plus) | not AAC, MP3, Opus, Vorbis or FLAC |
| the sound you chose is not the file's first | always | always |
| the subtitles have to be drawn into the picture | any | only a disc's own pictures; words are sent beside the film |
| this screen would not play the file as it is | it refused, whatever it said it takes | the same |

Converted, it is H.264 (8 bits, at most 1080 lines, 12 Mbit/s) with AAC in stereo: MPEG-TS for a television, MP4 in pieces for a
Chromecast. The player's own libmpv does it (`crates/player/src/make.rs`), into a pipe: nothing is written to the disk, a screen
that reads slowly holds it back, and hanging up ends it. An HDR film is brought down to an ordinary screen's colours. Going
elsewhere in a converted film begins a new conversion there; one in a file sent as it is does not.

### Limits

- Live channels are not sent (their addresses are passwords, and could not be paused).
- Windows' firewall asks once. If it is refused the device never fetches, and the app says so.
- A television tells its place to the second, so what is shown moves by whole seconds there.

## 2. A film with a friend (`crates/together`, `src-tauri/src/commands/together.rs`)

**The code** (`code.rs`) is all there is: a secret of 80 bits, the host's address at home, its address outside, and a relay if
one is set, in letters that cannot be mistaken for each other, with a checksum. Upper or lower case, spaces and dashes do not
matter. A new room has a new one; closing the room ends it.

**The way in**, tried in this order by the friend's app: the address at home, the address outside, the relay. Opening a room asks the
router to let one port through (UPnP, `crates/cast/src/router.rs`), for four hours, renewed while the room is open and taken
back with it. The panel says when that failed and what it means.

**The line** (`link.rs`) is Noise `NNpsk0` over TCP, keyed by the code. Without the code there is no answer at all.

**The rules** (`step.rs`) are pure, with no clock, network or player in them:

- The host's place is the room's. Everybody else follows it.
- What the host's clock says is worked out as NTP does, every two seconds, from the quickest of the last 45 answers.
- Out by 0.08 s or more: play up to 6 % faster or slower, pitch kept, until within 0.03 s. Out by more than 0.45 s: jump, aiming
  ahead by as long as the last jump took.
- What a person does is read from their own player, not from a button, so any way of pausing counts. A follower's is asked of the host
  and not undone while the answer is on its way. An order carried out late, or a slow film landing where it was sent, is nobody's wish.
- Somebody whose film is loading for more than a second is waited for, by everyone, for at most 45 seconds.
- A place told more than 3.5 seconds ago is not followed.

**What is said** (`room.rs`): which film (IMDb id, season, episode, name, year, length), where it is, who is there, and up to 300
letters a line, eight people, 200 lines kept while the room is open and none after. **Nothing of the film is ever sent.**

**When a line breaks** (E4), the film goes on. The friend's app calls again for a minute and says so; the host's says who left. When
the host closes the room or their PC, the friend is told and their film goes on alone, at its ordinary speed.

A room and another screen exclude each other. A kids profile has neither rooms nor a code.

## 3. A relay, for two homes no router will join (E5: nobody has to)

`sinephile-relay [address]` (default `0.0.0.0:4433`) is built with `cargo build --release -p sinephile-together`. It runs on any
machine both homes can reach. Its address, `name:port`, goes into the **host's** Settings, Network, Watch together; the code
carries it to the friend. It joins two callers who name the same meeting place (a hash of the code's secret) and passes on what
it cannot read: no accounts, no names, nothing written down. It takes at most 2,000 callers, 40 from one address, 32 MB a line.

## 4. Trying it with nobody there

`cargo run -p sinephile-together --example friend -- join CODE film.mkv Sam` is a second person: the shipped player with no window,
kept in step as the app keeps its own. `cargo run -p sinephile-cast --example screens` lists what answers on this network and what it plays, and asks nothing
else of it. The tests have a television, a Chromecast and a router of their own (`crates/cast/tests`).
