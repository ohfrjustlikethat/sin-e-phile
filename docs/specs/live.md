# Live Channels

Phase 25. Television from a playlist the person supplies: how a list and a guide are read, how a channel is played,
paused and recorded, and what happens when one does not come. The rules are in `crates/live`, the player's part in
`crates/player/src/live.rs`, the screens in `src/features/live/`, and the numbers in `docs/eval-results.md`, Phase 25.

**No channel, playlist or guide ships, and none is named** (ADR-0065). The page starts empty and says what it is for.

## 1. Bringing channels in (`bring.rs`)

A source is an address, a file, or a sign-in (server, name, password). It is read before it is added, so a wrong one is
refused at once and in words. Lists and guides are read again every six hours while the app runs; when a reading fails,
what was read before stays, and the Playlists page says why.

- **A list** (`m3u.rs`). M3U was never written down, so every rule is for something real lists do: quotes left open,
  commas in names, a guide's address in the first line under three spellings, films mixed in with the channels (left
  out), rows of `#####` as headings. At most 100,000 channels.
- **A sign-in** (`xtream.rs`) speaks the Xtream Codes API, whose servers all answer a little differently; a number may
  come as text and an empty list as `false`. A playlist's address that carries a sign-in is recognised as one, which
  also says how many streams the service allows at once and when the subscription ends.
- **A name** (`names.rs`) is taken apart: `UK: Harbour News FHD` is Harbour News, of the United Kingdom, in FHD.
- **A channel stays itself** between readings by its name and guide id, so a favourite survives the service moving it.

### Addresses are passwords

A service writes the subscriber's name and password into every address. All of a source's addresses are kept as one
block wrapped for this Windows account; the database holds none, the page is never given one, and a log says a host and
nothing after it (`plays.rs`, `crates/player/src/quiet.rs`).

## 2. The guide (`xmltv.rs`, `guide.rs`)

A guide for a few thousand channels is hundreds of megabytes of XML. It is read as it comes, one programme at a time,
gzip or not, and only what is wanted is kept: the person's own channels, from six hours ago (or as far back as the
service keeps a channel, seven days at most) to four days ahead. A programme with no end is given the start of the next.

**Whose programmes are whose.** The id decides where the list and the guide both give one. After that a channel is found
by its name with everything taken off that is not its name, and never across a border.

**Which film it is** (`titles.rs`). A name is only looked for in the catalogue when the guide says film or episode, and
only taken when there is one good answer: the year agrees, or it is ten times as well known as the next. "The News" is
also a film; a title under 1,000 votes is a coincidence unless the year is given.

## 3. Playing (`quality.rs`, `watch.rs`)

mpv opens every size of an HLS channel and never changes between them (measured, ADR-0066), so the app reads the list of
sizes itself and gives mpv one.

| When | What is done |
|---|---|
| Opening | The size asked for, or the best that needs no more than 75% of what the line was last found to carry. With nothing known, the best that fills the screen. |
| Stopping to wait, or under 3 s ready with a line slower than the picture | The next size down that fits. |
| 60 s settled at the present | The line is measured, every two minutes at most, and the best size it carries is taken in one step. If that fails within ten minutes, not for another ten. |
| Gone back in time | Never changed: it would lose the moment being watched. |

### When a channel does not come

A channel gives no notice, and mpv waits without end. The app decides:

- **10 seconds** with no picture: given up, marked with the reason, and the next channel is one press away.
- **12 seconds** standing still after it had played: opened again, up to three times; 30 steady seconds clear the count.
- A refusal, or something that is not television (a web page saying the subscription ended), is given up at once.
- "Too many streams" marks nothing: it says nothing about the channel.

**See which of these answer** asks a whole list, four channels at a time or fewer where the service allows fewer, by the
first 4 KB of each reply (`check.rs`, `answer.rs`). It is only ever done on request, because a service counts each as a
stream. A channel marked dead is dimmed, says why, and can be left out of the list.

## 4. Pausing and going back

What comes is kept on the disk while the channel is watched, up to 12 GB and never with less than 5 GB free. Within it
the person can pause, go back and return to the present. It is gone when the channel is left. Where the service itself
keeps what it showed (`archive.rs`, five ways of asking), a programme that is over plays from its start, as a film does.

## 5. Recording (`desk.rs`, `record.rs`)

A recording is a player of its own with no picture and no sound (ADR-0066), so it goes on when the viewer changes
channel. It begins a minute early and ends five minutes late.

- **Named for the library**: `Title (Year).mkv`, `Show/Season 01/Show S01E02.mkv`, or the title and when it was on. The
  film the guide's programme was found to be is attached directly, not guessed again from the name.
- **It breaks off**: after 20 s without growing, tried again every 15 s, in a second file. 90% of it is whole; less says
  so and why.
- **The PC**: woken a minute before, kept awake while recording. A recording running or due within a day keeps the app
  open, and closing asks. One whose time passed with the app closed says it was missed; none vanishes.
- **A service with one stream at a time**: said when the recording is set, and before the last stream is taken from it.

## 6. The screens (`src/features/live/`)

- **Channels**: one line each: what is on, how far in, and what is next. Only the lines on the screen are in the page,
  however many there are.
- **Guide**: hours across, channels down, the present an upright line. Down is what is on *there at the hour being
  looked at*, not the nearest box. What is looked at is said in full above it. Entered at what is on now.
- **On tonight, for you**: films and shows of the next eight hours that are in the catalogue, by taste; films already met
  are left out, and it needs three to appear.
- **Recordings** and **Playlists**.
- Coming back from the picture, both the list and the guide are on the channel that was being watched.

### The channel player's keys

| Pad | Keyboard | |
|---|---|---|
| Up, Down, LB, RB | Page Up, Page Down, N, P | The channel before or after |
| A | Space, K | Pause |
| Left, Right, LT, RT | Left, Right, J, L | Back and forward within what is kept |
| Y | G | The channels, over the picture |
| X | R | Record, or stop |
| Menu | O, C | Size, night mode, sleep timer, statistics |
| | 0 to 9 | A channel by its number |
| | End | The present |
| B | Escape | Back |

Pressing past several channels opens only the last. The channel's name is said at once; it is asked for 250 ms later.

## 7. What was not built

- **No built-in service** (ADR-0065), and no search for playlists.
- A recording does not change size when the line does.
- Checking a whole list never runs by itself.
