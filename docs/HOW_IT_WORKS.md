# How sin-e-phile works

A plain-English explanation of the whole system, assuming no prior knowledge.
`SPEC.md` §13.1 makes this a per-phase deliverable: it is updated every phase, and
by the end it should be readable start to finish by someone who has never seen the
project.

**Status: Phase 0.** Only the infrastructure exists. The sections below describe
what each subsystem *will* do and are marked `⬜ not built yet` until the phase that
builds them lands. That marking is deliberate — this file is not allowed to describe
things that do not exist as though they do.

Terms in **bold** are defined in [`GLOSSARY.md`](GLOSSARY.md).

---

## What the app does, in one paragraph

You search for a film, or browse recommendations. You press play. It plays — within
seconds, at the best quality your machine and connection can manage, in the language
you chose, with subtitles already in sync. You are never shown a list of torrents, a
file picker, or a resolution debate. The interesting part is everything that happens
between "press play" and "picture appears", and almost all of it is invisible.

---

## The shape of the whole thing

Two processes, talking over a typed boundary.

```
   ┌──────────────────────────────────────────────┐
   │  What you see: React + TypeScript            │
   │  running in WebView2 (the system browser)    │
   └───────────────────┬──────────────────────────┘
                       │  Tauri IPC
                       │  typed commands + events
   ┌───────────────────┴──────────────────────────┐
   │  What does the work: a Rust program          │
   │                                              │
   │  catalogue · search · taste · discovery      │
   │  source resolver · torrent · playback        │
   │  subtitles · local library · persistence     │
   └──────────────────────────────────────────────┘
```

The **frontend** draws things. The **backend** does everything else: it holds the
database, runs the search index, talks to peers, drives the video player, and
decides what to recommend.

They communicate over **IPC** — the frontend calls named commands and receives
events back. Phase 1 *generates* the TypeScript types from the Rust definitions, so
if a Rust function's signature changes, the frontend fails to compile rather than
failing at runtime in front of a user.

**Why this split?** Rust is fast, safe with threads, and the right language for a
torrent engine and a search index. React is the right tool for an animated,
poster-heavy interface. Tauri lets each do what it is good at, using the operating
system's existing browser rather than bundling a second one — which is what keeps
the whole app around 10 MB instead of 150 MB (ADR-0002).

---

## What happens when you press play

This is the path worth understanding, because nearly every subsystem is on it.
Every step is built (Phases 6–10).

**1. You click a film.** The frontend asks the backend to resolve it, passing the
internal media ID plus your language and quality preferences.

**2. The Source Resolver asks every backend at once.** *(Phase 6)* A backend is
anything that can supply a playable stream: your local filesystem, the Internet
Archive, a source you configured, a direct HTTP URL. They are queried concurrently,
each with its own timeout, so one slow backend never delays the others. Each returns
zero or more **candidates**.

The important design idea: a local file, a torrent, and an HTTP stream are all just
candidates. Nothing downstream knows the difference. That is why your own copy of a
film can appear beside streaming options with no special-casing anywhere
(`SPEC.md` §6.1).

**3. Everything is scored, once, by one function.** *(Phase 9)* Swarm health,
plausibility of size against claimed quality (a 700 MB "4K" file is a lie), codec
compatibility with your actual hardware, which audio languages are present, whether
subtitles come with it, and whether you already have it locally — a local file
always wins. The best candidate is chosen. You see none of this, unless you open the
expert panel, which shows the full ranked list and every score component. If the
chosen copy will not start, the next is tried without a word — within 10 seconds of
Play for a copy that never answers.

**4. If it is a torrent, the streaming scheduler takes over.** *(Phase 7)* This is
the hardest part of the project and it gets its own section below.

**5. The stream is served locally over HTTP.** *(Phase 7)* Whatever the source, the
backend exposes it at a `localhost` URL supporting **range requests**, so the player
can seek. The player therefore does not know or care whether it is playing a local
file or a torrent that is still downloading.

**6. Subtitles are found and aligned.** *(Phase 10)* In strict priority order:
tracks embedded in the file (perfectly synced already, and the most common case),
then sidecar files, then a hash match against OpenSubtitles, then other providers.
Whatever is found gets checked for sync, and corrected if needed.

**7. libmpv plays it, with our UI drawn over the top.** *(Phase 8)* mpv handles
decoding, hardware acceleration and rendering. Every control you see is ours; mpv's
own on-screen display never appears.

**8. While it plays.** *(Phase 11)* Pausing shows a panel about the film whose data was
fetched as playback began, so it paints in milliseconds. Near the end of an episode a
card offers the next one; a film's credits play out before an end card asks what you
thought. The scrub bar shows chapters and thumbnails made quietly in the background.

---

## The subsystems

### The catalogue — knowing what films exist `✅ Phase 4`

The app ships knowing about hundreds of thousands of films and shows, and works with
no API key and no network (ADR-0013). This comes from free bulk datasets — IMDb for
titles, years, cast, crew and ratings; MovieLens for the ratings patterns the
recommender needs; AniList for anime, which has its own numbering problems.

TMDB is layered on top for artwork and richer detail, and is **optional**. Without a
key you get a fully working app with typographic cards instead of posters — which,
for a film-focused app, is arguably a better look anyway.

**The analogy:** a library that owns a complete card catalogue but not the book
covers. It can still tell you everything about every book.

### Search — finding things by name *and* by meaning `✅ Phase 5 (meaning half below target)`

Two searches run at once over the same query.

The **keyword** search (**FTS5**, **BM25**) is good at exactness. Type `Heat` and it
finds *Heat*.

The **meaning** search turns your query into an **embedding** — a point in a space
where similar meanings sit close together — and finds catalogue entries whose
embeddings are nearby. This is what makes *"slow films about loneliness"* work, since
no film's description necessarily contains those words.

The two ranked lists are merged by **reciprocal rank fusion**, with a short-circuit
guaranteeing an exact title match always comes first. Both run locally. The whole
path, embedding included, must finish in under 80 ms at the 95th percentile — on a
weak machine.

A query that says what it is **not** — *"films about grief that aren't depressing"* —
is split at the negation (Phase 19): both searches look for *"films about grief"*, and
*"depressing"* is kept out, since one embedding cannot hold "not" and the word would
otherwise pull results toward itself.

**The analogy:** one librarian who remembers exact titles, and one who understands
what you are in the mood for. You ask both, then combine their answers.

### Sources — where a film can be watched `✅ Phase 6`

Everything watchable arrives through **one interface**. Your own file, a public-domain
film on the Internet Archive, a link you pasted, and an addon someone else runs are all
**sources**, and each answers the same two questions: *what do you have for this film?*
and *how do I play this one?*

A search asks every source at once, and each has its own stopwatch. A source that is
slow, broken or offline costs only itself: the others' answers appear as soon as they
arrive. The same film reached two ways shows once.

**Addons** are the way to add a source without changing the app. An addon is a short
description — its name, what it finds, and two web addresses — plus a service its
author runs. The app never runs an addon's code; it sends a question and reads the
answer, and it reads every answer as if it were written by an attacker.

**The analogy:** a reference desk that phones every library at once. The ones that
answer quickly are read out first, and a library that never picks up does not keep
anyone waiting.

### The torrent engine — why streaming is hard `✅ Phase 7`

BitTorrent splits a file into **pieces** and, by default, fetches the **rarest**
piece first. That is the right strategy for keeping a swarm healthy, and it is
exactly wrong for playback, which needs the *next* piece, now.

Naively switching to sequential order damages the swarm and still stalls, because
one slow peer holding the next piece blocks everything.

The scheduler is deadline-driven: a **priority window** of pieces just ahead of the
playhead is fetched urgently, everything else is fetched rarest-first in the
background, and when you seek somewhere unbuffered the window moves and
re-prioritises within two seconds. Target: **playing within eight seconds** on a
healthy swarm.

**The analogy:** a restaurant kitchen. Rarest-first is cooking whatever ingredient is
scarcest. Sequential is cooking strictly in order of tickets. What actually works is
cooking the dish being served *right now* first, while prepping the rest in whatever
order keeps the kitchen efficient.

### Subtitles — in sync on the first frame `✅ Phase 10`

Most tools give you an offset slider. That fails on the common case, because a
subtitle file made for a 25 fps master drifts **progressively** against a 23.976 fps
release. The error grows over the runtime, and no constant offset can fix a drift.

So the aligner solves for two things: a constant **offset** (an addition) and a
**framerate scale** (a multiplication). It extracts a speech/silence pattern from the
audio using **VAD**, builds the same shape from the subtitle timings, and slides one
against the other to find the best fit — **cross-correlation**.

It also scores its own confidence and **refuses to apply a low-confidence result**.
Making subtitles worse is worse than leaving them alone.

**The analogy:** two people clapping along to the same song, recorded separately. You
can work out both how late one started *and* whether they were clapping slightly
fast, by sliding the recordings against each other until the claps line up.

**Measured**, on eighty deliberately damaged subtitle files over ten synthetic films
(offsets, framerate changes, intros added and cut): all eighty land within 150 ms,
including the films held back from tuning, and subtitles for the wrong film are refused
every time. `docs/specs/subtitle-alignment.md` has the method and its numbers.

### The local library — identifying your files by looking at them `✅ Phase 12`

Point it at a folder and it works out what everything is. Filenames alone are not
enough — they are inconsistent, and ambiguous cases exist (`The.Batman` could be the 2022 film or
the 2004 animated series).

So it combines several weak signals: the title, year and episode the filename parser read,
the folders around the file, the file's duration from FFprobe, how popular each candidate
is, and whether a series actually has the episode the name claims. Several weak signals
agreeing beats one strong signal guessing. How sure it is depends on how far the best
reading is ahead of the next: two equally good readings are a question, not a coin toss.

Only genuinely uncertain files reach a **review queue**, resolved with one key or one
button on typographic cards; an answer is remembered for every file named the same way, so
a series is settled by its first episode. Being **wrong while confident** is the worst
failure here, so it is measured separately: 0.39% of what it accepts, against a 1% limit.

**The analogy:** sorting a box of unlabelled tapes by reading the spines, the shelf they
came from and how long each runs, and putting aside only the ones where two films share a
name and a year.

### Downloads — stream it, or fetch it first? `✅ Phase 13`

A swarm that delivers a little less than a film needs will play for a while and then pause.
So before Play is pressed, the film's page watches the swarm for three seconds and asks how
likely a pause is: the measured rate against the rate the film needs, allowing for how much
the rate wobbles and for how few people are sharing. Under a 10% chance, stream; otherwise
download, and say how long. A large film on a slow evening, on a connection that is much
faster at night, is suggested for tonight. The answer is one sentence, and the other choice is
always one press away.

A download goes into a queue that survives a restart and keeps the pieces it has, whatever
happens to it. When it finishes it is filed into the library already matched, so a
downloaded film is indistinguishable from one you already had. Your own qBittorrent can move
the bytes instead, but only the bytes: its search and feeds are never touched.

**The analogy:** a weather forecast for the evening's film, "70% chance of buffering", with
the umbrella (download it first) handed to you rather than lectured about.

### Profiles and a first run — who is watching, and what they like `✅ Phase 14`

Each profile is its own person: history, watchlist, ratings and taste never cross. A first run asks
three things, and every one can be skipped: a name; what you like, by picking films from a spread
across a century, by saying it ("slow and patient", "endings left open"), or by importing a history
from Letterboxd, Trakt, IMDb or MyAnimeList; and where to watch. An import is matched to the
catalogue carefully: where two films share a name and a year, it asks rather than guesses.

Kids profiles show only what is positively known to suit children, because a guess that lets the
wrong film through is worse than a smaller shelf.

**The analogy:** a good video shop's regulars each have a card; the clerk who knows your card does not
recommend from someone else's.

### Taste and discovery — the reason to use this at all `✅ Phases 15, 17, 18`

The taste model does not average you into one vector, because someone who loves both
Tarkovsky and slasher films is not described by their midpoint. Positive signals are
clustered into 3–8 taste **modes**, each with its own vector and weight, and old signals
fade. It also learns *negative* preferences from what you abandon, and where you abandoned
it: bailing at 5 minutes and at 80 minutes mean different things. A taste screen says the
modes back in sentences and lets you correct each one. That much exists (Phase 15).

Recommendations (Phase 17) combine closeness to each mode with **collaborative filtering** — "people who loved
this also loved" — built on this machine from MovieLens' ratings, so there is no server and no other users involved;
AniList's and TMDB's recommendations stand beside it, and a film nobody has rated yet reaches you through the people
who made what you loved. Each of your taste modes gets its share of the rail, every card says why it is there, and
everything they are built from is brought up to date at each launch.

Discovery (Phase 18) adds five more ways of choosing beside "where your taste points": a **stretch** (close
to a taste of yours, one step outside it: "Like Stalker, but from the 1990s"), a **bridge** between two of your
tastes, your **blind spot** (acclaimed films from a decade, genre, country or movement you have never watched),
the **canon** you have not seen, and **deep cuts** almost nobody has. Every label is a claim the app checks
against the facts before it says it. A **bandit** (Thompson sampling) learns which kinds you actually finish and
gives them more of Home, within a **floor**: even someone who refuses every discovery card still gets a fifth of
Home's recommendations from them, because a filter bubble is an optimisation failure, not an inevitability. A
Comfort to Adventure setting says where to start, and "not for me", "not right now" and "already seen" on any
recommended card teach it. **Surprise me** (beside Search, or RT on a controller) opens one film Home would
recommend, ready to play; and **mood shelves** ("Slow and beautiful", "Tense, under 100 minutes") are found by what
films are about, not their genre. How it all fits: `docs/specs/discovery.md`, and the story of building it:
`docs/case-studies/discovery.md`.

**Your ratings** are what all of it stands on. Any title can be rated in half stars, as on Letterboxd: from its page,
from any card's menu, after a film ends, or many in a row on the Rate films screen. A show is rated season by season,
and counts as the average of its rated seasons. A rating adds to what watching already said. How: `docs/specs/ratings.md`.

**The analogy:** a friend who knows your taste well enough to predict what you will
like, but who is also willing to say "I know this is not your usual thing, but trust
me." And who notices when you did not like it.

---

## The parts that exist today

### The catalogue ✅ `Phase 4`

**2,702,737 titles**, ingested from the IMDb datasets on this machine, with
**no API key of any kind** — 855,703 of them in a "core tier" that also carries cast,
crew and alternative titles, plus 539,817 episodes and 6,245 anime, by Wikidata's list, with
their numbers at AniList and MyAnimeList.

The interesting part is not the size, it is what the pipeline refuses to do.

**It refuses to guess.** The catalogue contains 568 items called `home` and 486 called
`alone`, so what is anime is not decided by a name. Wikidata holds each title's number at
IMDb beside its number at AniList, and those two are joined and nothing else (ADR-0072).
It began otherwise: until Phase 27 AniList's list was matched by title and year, which
made *Bohemian Rhapsody* a series, for a drawn music video of that name.

**It refuses to be interrupted destructively.** Every stage is resumable, and a
checkpoint is committed *in the same transaction as the work it describes* — so a
process killed mid-run resumes exactly, never duplicating and never skipping. A step also gives way:
only one thing can write to the database at a time, so it works out what to write first, writes a
little, and lets whoever is waiting in before it goes on.

**Every scope decision was measured rather than predicted.** Four size predictions
early in the phase were wrong in both directions, so the practice changed: load a
sample, weigh it, then decide. Episodes cost 410 bytes each (measured three times,
within 2%), so they are loaded for all anime plus any series with 5,000+ votes.

Full numbers, including what each decision cost: [`eval-results.md`](eval-results.md).

### Artwork and search infrastructure ✅ `Phase 4`

Posters are re-encoded to lossy WebP — **42.1% smaller, measured on real film stills**
rather than on a synthetic gradient — and cached under a size budget that evicts
least-recently-*used*, not least-recently-written. Each image carries a **blurhash**: a
~30-character string that renders as a blurred version of the actual poster, so a
loading rail is never a grid of grey rectangles.

The semantic-search embeddings are produced by a separate, resumable job into a
**checksummed artefact that records the model it was built with** — and the application
refuses to load one whose model does not match. That refusal matters more than the
checksum: a corrupt file fails loudly, but a *mismatched* one fails silently, with
search simply getting worse and nothing to point at.

**TMDB remains entirely optional.** No key ships, ever; each user supplies their own,
per profile, and it is encrypted at rest. Everything above was built without one.

### Search ✅ `Phase 5`

Three tiers in a fixed order: an **exact title** bypasses ranking and is always first;
then **keyword** (BM25) and **meaning** (bge-small embeddings over 119,874 documents
with real synopses, in an HNSW index) are fused by rank; then **fuzzy** matching, only
when the rest found almost nothing. Phrases like "from the 1950s" or "directed by" are
parsed into filters before any of it, because models are bad at numbers. Exact titles
and filters work very well; searching by meaning works poorly (nDCG 0.047 against
0.75), and [`docs/case-study/search.md`](case-study/search.md) explains why.

### Sources ✅ `Phase 6`

`crates/source-protocol` (the interface, the manifest and the wire format, with
validators that treat their input as hostile) and `crates/sources` (the resolver, the
registry with health, the backends, the addon install flow, and search backfill). The
resolver gives every source its own task and its own 8-second budget; the registry
stores on/off, order, and counts of answers, failures and time-outs. The Internet
Archive backend is tested against recorded responses and once against the live
service. Settings → Sources is the screen.

### The torrent engine ✅ `Phase 7`

`crates/torrent`: librqbit in-process, a loopback HTTP server that turns any file in a
torrent into a seekable stream for the player, file selection, the seeding policy, a
fast failure for dead swarms, and adapter binding so a dropped VPN stops traffic
instead of leaking it. Tested against a real two-engine swarm built on loopback for each
test. How it schedules: `docs/specs/streaming-scheduler.md`.

### The player ✅ `Phase 8`

`crates/player` wraps libmpv (loaded at run time, one pinned build) and the native
window it draws into; `crates/playback` turns a catalogue row into "open this, from
here" by asking the sources, ranking what they offer and resuming from the saved
position. The app's controls are HTML drawn over the video through holes cut in the
video window, and pausing swaps the video for a still frame so the pause screen can dim
it. A keyboard and an Xbox controller send the same intents. How the window, the holes
and the threads fit together: `docs/specs/player-embedding.md`.

### Choosing a source ✅ `Phase 9`

`crates/selection` scores every copy the sources find on nine terms — language, quality,
plausibility, length, health, compatibility, throughput, encoding, subtitles — and ranks
them with rules first: a fake is last, a copy that misses your choice comes next, your own
file comes first. Fakes are caught by too few bytes for the claimed quality, a length that
does not match the film, or a name that contradicts itself; never by a list of names. The
film page offers the languages and qualities the honest copies carry, says why it chose a
copy, and (Ctrl+Shift+S) shows the whole arithmetic. A copy that will not start is replaced
by the next. Every term and weight: `docs/specs/source-scoring.md`.

### The player experience ✅ `Phase 11`

Everything around the picture. A series page lists seasons and episodes and says when the
next one airs. Pausing opens a panel (cast, crew, ratings, more like this) whose data was
fetched when playback started. An episode's last 30 seconds offer the next one with a
countdown; a film's credits play in full, then an end card. The scrub bar shows chapters
and thumbnails from FFmpeg sprite sheets made at low priority. Picture-in-picture, a mini
player in the corner while you browse, sound timing, picture adjustments, statistics and a
shortcuts list generated from the same table the keys use. With a controller, every text
field gets the TV keyboard. Checked on all three tiers in the real window. How the pieces
fit: `docs/specs/player-experience.md`.

### The local library ✅ `Phase 12`

`crates/filename-parser` reads what a name says. `crates/library` identifies (weighted
signals, a confidence from the lead, accepted at 0.75), scans (walk, reconcile, identify in
parallel, probe only the uncertain), watches (ReadDirectoryChangesW through `notify`, a
rename kept a rename) and runs the review queue. The local source answers from the library,
so a film on this PC sits beside every other copy on its page. How it all fits:
`docs/specs/library.md`.

### The taste model ✅ `Phase 15`

`crates/taste`: signals weighed and decayed, modes by weighted k-means with k by silhouette,
recommendations across modes with a popularity prior, axes with the statements as priors, the
modes described in sentences, corrections per profile, and a model cache rebuilt in the
background after a watch. The taste screen is reached from Settings → Profiles and from Who's
watching?. How it all fits: `docs/specs/taste-model.md`.

### The recommender ✅ `Phase 17`

`crates/recommend` (the item-item matrix and the ranker) and `crates/taste/src/hybrid.rs` (the candidates): about a
thousand candidates from four pools, one score, a rail picked for variety within caps and calibrated to the profile's
taste modes, and a reason for each pick. Kept current at every launch (ADR-0054): MovieLens' newest release, meaning
for titles without it (`crates/catalogue/src/meaning.rs`), AniList's and TMDB's recommendations
(`crates/catalogue/src/live.rs`), "Rising now", and each source's last update in Settings. Judged on MovieLens users it
never learned from (`eval recommend --whole`). How it all fits: `docs/specs/recommender.md`; the story:
`docs/case-studies/recommender.md`.

### Browsing surfaces ✅ `Phase 19`

The screens a person browses, in the Index design the author chose (ADR-0058): Home's feature band and numbered rails
(arranged per profile), Films and TV Shows as an index held in memory (`crates/search-engine/src/browse.rs`), title
and person pages. Continuity across a relaunch or a crash (`src/lib/continuity.ts`), a
design lint for §9.0's banned list in CI (`tools/design-lint`), and Appendix F's 27 items, from Playable now
(`crates/sources/src/playable.rs`) to System status and a title's extras. Measured in the built app by
`tools/uiaudit/home.mjs` (render, cross-fade, Tab order, 1024x640, layout shift) and walked by pad alone in
`controller.mjs`; reviewed by the author on `tools/shots`'s screenshot set.


### The watchlist and sync ✅ `Phase 20`

The Watchlist and named lists in the person's order, with priority, notes and tags (`crates/persistence/src/repositories/
lists.rs`); smart views over any list, from what the sources offered for each title, recorded on every plan and by a
daily check (`crates/taste/src/views.rs`, `docs/specs/smart-views.md`); files out and back (a Letterboxd export whose
round trip is exact, MyAnimeList's XML) and in (Netflix, Kodi, Jellyfin) in `crates/imports`; Trakt both ways through
the person's own app, under nine written rules (`crates/sync`, `docs/specs/sync.md`, ADR-0059); watch stats and share
cards (`crates/taste/src/stats.rs`); private sessions, following a show with an Upcoming page, and backups with a
daily copy and a launch check (`crates/persistence/src/backup.rs`).

### The low-end machine ✅ `Phase 22`

The budgets in SPEC §2.3 are measured where they are hardest: the app is started inside a Windows job that gives it
4 GB for its whole process tree, two CPUs and no hardware decode (`tools/tier0/launch.py`, ADR-0061). What it does not
need, it does not hold: the language model and the Films and TV index load when wanted and are let go when idle, so the
whole app idles at about 170 MB. The database's hot reads were checked statement by statement (`tools/perf/query_plans.py`),
CI counts the allocations of the hot paths and fails a 10% rise, and every cache has a budget (docs/PERFORMANCE.md).

### The vision layer ✅ `Phase 23`

On a fast PC, pausing a film names the actors in the frame: two small models find the faces and turn each into numbers,
which are compared with the published photos of that film's own cast and nobody else (`crates/faces`,
`docs/specs/who-is-on-screen.md`, ADR-0064). When it is not sure it says nothing. The same phase makes subtitles for a
film that has none: Whisper listens on the PC and writes them while the film plays (`crates/whisper/src/film.rs`,
`docs/specs/made-subtitles.md`). Both are fetched by choice, and a slower PC shows no sign that they exist.

### Binge intelligence ✅ `Phase 24`

A show knows its own shape. Behind everything else, FFmpeg reads each episode down to small prints of its sound and
pictures; the stretch near the start that comes back in the other episodes is the opening, one that shows pieces of
earlier episodes is a recap, and the credits are found from the end (`crates/segments`, `crates/binge`,
`docs/specs/binge.md`). The player then offers Skip, learns what a person always skips, makes the next episode ready while
this one ends, and plays it in the same window. A show remembers its sound, subtitles and their shift; a season is
downloaded in one press or the next few kept; and the player gained night mode, a second subtitle language, a repeated
part, a sleep timer and a reason when a stream stalls. A PC too slow for the reading has everything but the Skip buttons.

### Live channels ✅ `Phase 25`

A person's own playlist and guide are read as they come, into the database, and the page only ever holds the channels on
the screen (`crates/live`, `src/features/live`, `docs/specs/live.md`). The player opens a channel as it does a film, but a
channel can stop without a word, so a small set of rules watches it several times a second: wait, open it again, take a
smaller picture, or say that it is not coming (`crates/live/src/watch.rs`, ADR-0066). What arrives is kept on the disk
while it is watched, which is what pausing is. A recording is a second player with no picture, so it goes on whatever is
watched, and its file is named so that the library knows it. Addresses are treated as passwords throughout.

### Manga, comics and books ✅ `Phase 26`

One crate opens nine kinds of file (`crates/reading`): it looks at the first bytes, reads within bounds, and hands on
pages or words, never the file's own markup. What there is to read is listed from Wikidata and told by Wikipedia on each
PC (`crates/catalogue/src/works.rs`), and a work is stored as a series is: its volumes and chapters are its episodes, a
page is a position, a finished volume a viewing, so stars, lists, history and the archive work without a new table. A
file is matched to a work by its names (`crates/works`), and one nobody knows is a work of its own. The reader draws the
pages near the one looked at, through an address only the app answers, and finds a page's panels by the empty lines
between them (`panels.rs`). A story is turned into numbers by the films' model, so what to read comes from what was
watched, and the other way (`crates/taste/src/reading.rs`). A chapter can come from an add-on the person installed, into a
cache; AniList is kept in step both ways (`docs/specs/reading.md`, `docs/specs/sync.md` 6, ADR-0067, ADR-0068).

### Another screen, and a friend ✅ `Phase 27`

**A television or a Chromecast** is asked for on the home network when "Play on" is opened (`crates/cast`). The film goes to it
from a small server on this PC that answers only that device, as it is whenever the screen can play it, and otherwise
converted as it is watched by the same libmpv that plays it here, with the reason shown (`plan.rs`,
`crates/player/src/make.rs`). While it is there, what the page hears of the player is that screen, so every control is the
one there was. **Watching together** is a sealed line between two PCs, opened by a code that says where the other is and holds
the key (`crates/together`): one player leads, the others measure how far off they are and walk it off a few per cent
faster or slower, and the film itself is never sent. There is no server; a relay anybody can run is there for two homes whose
routers let nobody in. How it all fits: `docs/specs/connected.md`, ADR-0070, ADR-0071.

### Windows itself ✅ `Phase 21`

Where the app meets Windows: Explorer's right-click entries, file and `magnet:` associations and start with Windows,
written from one manifest under the person's own registry hive and removed exactly as recorded (`crates/shell`,
ADR-0060); a COM DLL that shows a library film's poster as its thumbnail in Explorer (`crates/shell-ext`); the media
keys and flyout, the jump list, taskbar progress and notifications (`crates/desktop`); voice search by Windows' speech
or, on Tier 2, Whisper on the PC (`crates/voice`, `crates/whisper`); and the library and download rules of Appendix F
for this phase, from `.nfo` ids and library health to seeding, a storage rule and asking before quitting mid-download.

### Ready to watch ✅ `Phase 16`

The phase that made the release build usable. TV folders are read by their nearest naming folder and
`Season N` (`crates/library/src/folders.rs`); the catalogue checks hourly whether IMDb's files have
changed and refreshes only then, with AniList airing and TMDB "showing now" beside it
(`crates/catalogue/src/freshness.rs`); Home's rails follow the author's order; the player answers the pad
like a TV, the right stick scrolls whatever is under focus, and subtitles are styled, found, synced and
loaded from inside playback. Everything is reachable by pad: a select opens as a list the D-pad walks
(`src/app/PadPicker.tsx`), a slider steps with Left and Right, and focus that falls to the page when its
control goes is put back near where it was (`src/lib/gamepad.ts`). The author's ten rounds of fixes after
using it added a poster grid for search, a title's backdrop and poster (ADR-0052), search by meaning carried
in the installer (ADR-0053), and one way back on every screen. How it all fits:
`docs/specs/ready-to-watch.md`.

### Profiles ✅ `Phase 14`

Migration 0024 and an active profile in `AppState`; `crates/imports` (four services' exports, matched
without guessing); `crates/taste` (statements, the seed vector, Home's rails, onboarding's rounds); the
first-run wizard and Home's first version. How it all fits: `docs/specs/profiles.md`.

### Downloads ✅ `Phase 13`

`crates/downloads`: a pure queue planner, a manager ticked once a second, two backends
(librqbit, the user's qBittorrent over its Web API, falling back), filing into the library,
the advisor (stall probability, disk, the hour, taste) and storage (watched first, clearing a
download's own folder). The Downloads page and the advisor under Play are pad-complete. How
it all fits: `docs/specs/downloads.md`.

### The posture guard ✅ `Phase 0`

The app ships **no content sources** — that is architectural, not a disclaimer
(ADR-0006). But a rule that must hold across 28 phases will eventually be broken by
accident, so it is enforced by a program rather than by discipline.

`tools/guard/` runs before every commit and on every push, checking the working tree
*and every version of every file that has ever existed in the history*. It looks for
structural shapes (magnet links, bare infohashes, tracker URLs), for known-bad names
via a **hashed** list — so that forbidden names never appear in plaintext even in
the list itself — and for any source domain not explicitly declared and justified.

It is **verified rather than trusted**: 30 self-tests covering both what must be
caught and what must not, using domains that RFC 2606 guarantees can never be real,
so the guard can be proven to work without a real forbidden string ever entering the
repository.

Full detail: [`tools/guard/README.md`](../tools/guard/README.md).

### `doctor` ✅ `Phase 0`

Checks every prerequisite and says precisely what is missing and how to install it.
It also distinguishes "not installed" from "installed, but this terminal has a stale
`PATH`" — a genuine Windows behaviour that otherwise sends you reinstalling something
you already have. It also wires up the git hooks, which do nothing until it runs.

### The state files ✅ `Phase 0`

`PROJECT_STATE.json` is the machine-readable resume point. Its phase table is
**generated from `SPEC.md`** rather than typed, so it cannot drift from the
specification, and it is validated against a schema that **refuses to let a criterion
be marked done without evidence**. `PROGRESS.md` is generated from it. `SESSION_LOG.md`
is the append-only history.

The reason for all this machinery: this project runs for months across many sessions
with long gaps. Whether the state file can be trusted is the difference between
resuming and re-deriving.

### The design system ✅ `Phase 2`

Every colour, size and duration is a CSS custom property in `src/styles/tokens.css`.
Tailwind's own default palette is deliberately **not** re-exported, so writing
`bg-slate-800` does not resolve — the wrong colour fails rather than merely being
discouraged.

`src/design-system/` holds 21 components, each shown in every state — including
loading, disabled, error and empty — in a dev-only gallery at `#design`. A component
that only looks right in its happy state is not finished.

The most interesting piece is `Rail`, the horizontally-scrolling row. It virtualises:
with 500 cards it mounts about 14, which is what keeps it at 60fps. Virtualisation
has two consequences that are not obvious and that both failed silently here:

- The scroll track is enormous (97,060px for 500 cards), so any ancestor that
  refuses to shrink below its content will expand to match it. That happened, the
  component measured its own viewport as 97,060px wide, and it mounted all 500
  cards while appearing to work perfectly.
- Only the mounted cards exist in the DOM, so plain Tab navigation reaches about
  thirteen of them and then leaves. The other 487 were unreachable by keyboard.
  The rail is therefore **one** tab stop with arrow-key navigation, which scrolls
  each card into existence just before focusing it.

Neither was visible on screen, which is why `tools/uiaudit` exists: it drives the
real gallery in headless Chrome and measures frame times, focus rings, keyboard
reach and `prefers-reduced-motion`. It and the contrast audit run on every push, and
both were verified to fail on a reintroduced regression before being trusted.

### The database ✅ `Phase 3`

One SQLite file in `data/`, next to the executable, so the whole app is a folder you
can copy to a USB stick and keep using.

The design decision worth knowing is that **a film, a TV episode, an anime season and
a manga chapter are all the same kind of thing** — one `media_items` table with a
`kind` column. It means search, the watchlist, viewing history and the recommender
all point at one type instead of four. It also meant that adding manga, in
Phase 26, needed no database migration, because all eight kinds were allowed from the first day.

The other one is episode numbering. A long-running anime genuinely has no single
correct episode number: one source says season 3 episode 7, another says episode 59,
a third restarts at 1 every cour. Those do not convert into one another by
arithmetic, because the cours are uneven and the sources disagree about whether recap
episodes count. So the database records **what each source said**, and identifying a
file is a lookup rather than a calculation. Phase 12 has to be right about this more
than 99% of the time.

Your viewing history can be exported to a file and carried to another machine. It
refers to films by their public IMDb-style ids, never by internal row numbers —
those are assigned in the order things were ingested, so the same film is a different
number on every installation, and an export keyed on them would restore a history
pointing at the wrong films while looking perfectly fine.

---

## Where to look in the code

| Want to understand | Look at |
|---|---|
| How the legal posture is enforced | `tools/guard/` + `docs/adr/0009`, `0010`, `0011` |
| Whether your machine can build it | `tools/doctor/doctor.py` |
| Why the state file cannot drift from the spec | `tools/state/build_state.py` |
| Why evidence-free claims are impossible | `docs/schemas/project-state.schema.json` |
| Why any technology was chosen | `docs/adr/0002`–`0008` |
| What could go wrong, and the pre-decided response | `docs/RISKS.md` |
| What is deliberately undecided | `docs/DECISIONS_PENDING.md` |
| How the design system fits together | `docs/specs/design-system.md` + `src/styles/tokens.css` |
| Why the visual direction is what it is | `docs/adr/0023`, `0024` + `docs/design/mockups/` |
| What a screenshot cannot check | `tools/uiaudit/run.mjs` |
| The schema, and why it is shaped that way | `crates/persistence/migrations/` + `docs/adr/0025` |
| Why anime episode numbering is hard | `crates/persistence/migrations/0003_series.up.sql` |
