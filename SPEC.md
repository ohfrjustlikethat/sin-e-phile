# sin-e-phile — Master Build Specification & Claude Code Operating Prompt

> **How to use this document.** Save this file to the repository root as `SPEC.md` before anything else exists. In every Claude Code session, this document is the constitution: it outranks convenience, it outranks "we could just", and it outranks anything you remember from a previous session. Start session one by pasting the "Session Zero Instruction" at the bottom of Section 10.

---

## 1. Mission

Build **sin-e-phile**: a Windows desktop application that unifies three things nobody has successfully unified — streaming, torrenting, and your own local film library — behind a single, beautiful, genuinely intelligent interface built for people who take film seriously.

It is a media *engine*, not a media service. It ships with no catalogue of its own. What it ships with is the machinery: a semantic search engine, a taste model that learns and deliberately pushes back against itself, a torrent engine that streams, a player that rivals commercial ones, and a local-library matcher that identifies your files by looking at them rather than trusting their names.

This is a portfolio project. Its author is a student, new to both Rust and React, who intends to show this repository to employers and be able to explain every part of it in an interview. **That constraint is as binding as any technical requirement in this document.** Code that works but that the author cannot explain is a failure condition.

---

## 2. Non-Negotiable Constraints

These are not preferences. Violating any of them is a defect.

### 2.1 Legal posture — read this before writing a line of code

The application **ships with zero content sources**. No indexer URLs, no scraper implementations for specific torrent sites, no bundled addon list, no seed data pointing at infringing sources — not in the code, not in the config, not in test fixtures, not in documentation examples, and **not in git history**.

What the repository contains instead is:

- A **source addon protocol**: a documented, versioned interface that any source backend can implement.
- A **declarative addon manifest format** (TOML/JSON, no executable code) so a source can be described as data rather than shipped as an implementation.
- **Stremio's add-on protocol, spoken beside the app's own** (ADR-0047): a user can paste the address of a Stremio add-on they already use (or its `stremio://` link). It is asked by IMDb id, held to the same limits as any add-on, and named by the app as little as any other: not at all.
- A **community addon catalogue browser** that fetches a catalogue from a URL the *user* supplies. No default URL ships.
- Working reference backends against **unambiguously legal sources only**: the local filesystem, the Internet Archive's public-domain collection, and user-supplied M3U/direct HTTP.

This is precisely Stremio's architecture, and it is why Stremio still exists while Popcorn Time's forks were removed from GitHub. It costs the user nothing — they configure their own sources in thirty seconds — and it is the difference between a repository that impresses a hiring manager and one that gets taken down.

**When any phase is tempted to add a "convenient default", the answer is no.** If a feature genuinely cannot be demonstrated without a source, demonstrate it against the local-filesystem backend or the Internet Archive backend.

Documentation must never include a specific indexer name, URL, or scraping example. Write `https://example.com/addon/manifest.json`. Examples and test vectors use RFC 2606 reserved domains — `.invalid`, `.test`, `.example`, `example.com` — which no registry can ever issue (ADR-0009).

**Test fixtures containing real-world filenames** (§12.2, Phase 12) follow a redaction policy (ADR-0011). **Release-group tokens are kept verbatim** — a release group is not an indexer, and group identity is a genuine quality signal the Phase 9 scorer uses. **Site tags inside filenames are replaced at authoring time** with synthetic `[SITE01]`, `[SITE02]` tokens, allocated per distinct *shape* so the corpus keeps its variety of tag position, bracket style and casing. The mapping from synthetic token to real site is never recorded anywhere, so there is nothing to leak. The parser still learns the lesson that matters, which is positional and structural — strip a bracketed distribution tag in leading or trailing position — and is indifferent to the string inside the brackets. `fixtures/filenames/README.md` documents that redaction occurred, so nobody mistakes a redacted corpus for a synthetic one.

### 2.2 Understanding over velocity

The author is new to Rust and to React. Therefore:

- Prefer the clear implementation over the clever one. If an abstraction saves 30 lines but requires understanding four Rust traits to follow, don't build it yet.
- Every phase produces a **learning note** (Section 13). This is a deliverable, not a nicety.
- When introducing an unfamiliar concept — lifetimes, `Arc<Mutex<>>`, async cancellation, React's rendering model, Tauri's IPC boundary — explain it *in the learning note* with reference to the actual code just written, not in the abstract.
- Never write more than roughly 400 lines of new logic without recording what it does and why — **as bullets in the phase learning note, not as a mid-session pause** (ADR-0016). The explanation is still mandatory; interrupting the session for it is not.
- If a phase requires a genuinely advanced technique, say so explicitly and explain the simpler alternative that was rejected and why.

### 2.3 Performance and the low-end machine

The app must be excellent on a weak Windows PC. Not "degraded but functional" — **excellent**. The optional extras (Section 8) may disappear on low-end hardware; the core promise may not.

Hard budgets, enforced by the performance phase and checked in CI where feasible:

| Metric | Budget |
|---|---|
| Cold start to interactive home screen | < 2.0 s (Tier 2), < 4.0 s (Tier 0) |
| Search keystroke → results rendered | < 80 ms at p95, **including query embedding** (§8, ADR-0015) |
| Press play → first frame (cached/local) | < 500 ms, with the sound device awake; a sleeping device's wake (about 1 s on the development machine) is waited for, so picture and sound start together, and is recorded beside it (ADR-0063) |
| Press play → first frame (healthy swarm) | < 8 s |
| Idle RAM, app open, nothing playing | < 250 MB (Tier 0) |
| Home screen scroll | 60 fps sustained, no dropped frames |
| Installed size | < 200 MB **including the player** (libmpv, carried beside the exe), excluding optional models and downloaded artefacts (§2.7, ADR-0014, ADR-0062); sizes as Windows counts them |

**Every budget in this table is a Tier 0 number unless the row says otherwise, and Tier 0 is what governs.** Individual phases may state tighter targets for the dev machine — Phase 1's "< 2 s to interactive" and "idle RAM < 200 MB" are **Tier 2 dev-machine** numbers, not replacements for the Tier 0 budgets here. Where a phase states a performance target, it must name the tier it applies to. Both sets are tracked in `docs/PERFORMANCE.md`.

### 2.4 Windows only

Do not add cross-platform abstractions "for later". Use Windows APIs directly where they give a better result. Keep platform-specific code in clearly named modules so a future port is *possible*, but do not pay for portability now.

### 2.5 Portable by default

All application data — database, profiles, taste models, metadata cache, downloaded media index, logs — lives in a `data/` directory **next to the executable**. The whole app is a folder you can move to a USB stick or another machine and it keeps working. Provide an installed mode that uses `%APPDATA%` as an opt-in, not the default.

### 2.6 Zero-cost operation

The application must be fully functional with no paid services. Every external dependency must have a free tier sufficient for personal use, or a free fallback. Where a paid service (a debrid provider) improves things, it is a strictly optional backend behind the same interface, and its absence is never a degraded experience — it is simply the default experience.

### 2.7 No telemetry

Nothing leaves the machine except explicit user-initiated requests to APIs they configured. No analytics, no crash reporting to a server, no "anonymous usage statistics". Crash logs are written locally. State this in the README as a feature.

**Static asset downloads are permitted and are not a violation** (ADR-0014). Fetching the ONNX model, the IMDb and MovieLens datasets, or a precomputed embedding artefact published as a versioned GitHub Release asset is not "a server component" in the sense §5 forbids: there is nothing operated, nothing paid for, and nothing whose downtime degrades a running installation. A published embedding artefact is applied to an install **by IMDb id** (ADR-0051), never by the producer's row positions, which no install shares. Every such download must be **consented to, with its size shown, before it happens** — never fetched in the background, never assumed. **One stated exception** (ADR-0050, the author's decision): setting up a **new** install is consent to what setup says it fetches — the datasets, and the search model and meaning index, which setup starts once the catalogue is searchable and shows with their size. An existing install is offered them, never fetched unasked. **An installed copy fetches nothing for search by meaning** (ADR-0053, the author's request): the installer carries the model, its tokenizer and the published meaning file, checked against the published hashes when the installer is built, and the index is built on the machine once the catalogue is searchable.

### 2.8 This specification is amendable — deliberately, never casually

A 28-phase project will discover that some decision here was wrong. That is expected and healthy. What is not acceptable is silent drift, where the code and the spec diverge until the spec is fiction.

**To change this document:**

1. Write an ADR explaining what was learned and why the original decision no longer holds.
2. Edit `SPEC.md` directly. Do not leave stale text and patch around it.
3. Bump `spec_version` in `PROJECT_STATE.json` (minor for a clarification, major for a reversed decision).
4. Record the amendment in `SESSION_LOG.md` and in a running `## Amendments` list at the bottom of `SPEC.md` — one line each: date, section, what changed, ADR number.
5. **Approval** (ADR-0040): Claude Code amends the spec on its own judgement and lists every amendment in its next report. The author's explicit approval is required first only for an amendment in ADR-0040's reserved list — the legal posture, anything irreversible outside the repository, a locked technology or the licence, cutting a Tier B deliverable, or a genuine doubt about what the author wants. The spec is still the author's: they can reverse any amendment, and the record makes that easy.

**Never** implement something contrary to this document and plan to update the spec afterwards. Amend first, then build.

If Claude Code finds itself thinking "the spec says X but Y is obviously better here" — that is exactly the moment to amend it, in the open, before building Y. Not to build Y quietly.

---

## 3. Product Definition

### 3.1 Navigation

Six top-level surfaces, permanently present as tabs in the **masthead**, the single bar
across the top of the window that is both title bar and navigation (§9.4, ADR-0037):

1. **Home** — the taste engine's canvas. Continue Watching first, then adaptive rails.
2. **Films** — browsable film catalogue, with Continue Watching scoped to films.
3. **TV Shows** — browsable series catalogue, Continue Watching scoped to series, with proper season/episode handling. Anime lives here and in Films depending on form, but is always identifiable and filterable as anime.
4. **Watchlist** — saved items, with sub-organisation (lists, priority, "available now" vs "hard to find").
5. **Live Channels** — added in Phase 25; the tab exists from Phase 19 with an honest empty state.
6. **Reading** — manga, webtoons, comics, light novels and books (Phase 26, ADR-0067): what is being read, what is on this PC, what to read from what is watched. The masthead drops the wordmark's word before it lets a tab wrap.

**Search is always visible and always one action away**: a labelled **Search** button in
the masthead, `/` or `Ctrl+F` from anywhere, and `Ctrl+K` for a command palette that
searches media, actions, and settings. The masthead's right side also holds Downloads
(with live progress), Settings, and the profile avatar once profiles exist.

### 3.2 The core loop

Search or browse → pick something → the app decides **how** to get it → it plays, in seconds, at the best quality available, in the language you want, with subtitles already in sync. The user never sees a torrent, never sees a file list, never sees a resolution debate. They see a play button.

### 3.3 The experience promises

- **Everything is one thing.** A film you have locally, a film available via a configured source, and a film you can stream directly are the same object in the UI with different availability badges. Search "The Batman" and see one card that knows it exists in your `D:\Films` folder in 1080p, is available in 4K from a configured source, and has a Hindi dub available.
- **Quality is never withheld.** If 4K exists and your machine and connection can handle it, you get 4K. Selecting quality is a preference, not a paywall. (This is an explicit rebuke of commercial streamers, and belongs in the README.)
- **Discovery is the product.** An app with everything is worthless without a reason to choose. The recommender is not a feature bolted on at the end — it is the thing that makes the catalogue navigable.
- **Current on every launch.** New films, series and anime reach the catalogue, search by meaning and the recommendations at every launch, with nothing for the user to do. The catalogue's refresh (ADR-0030) is the trigger; everything derived from it follows in the background (ADR-0054): meaning vectors for every title without one (what it added, and what the published meaning file left out), "people who loved this also loved" kept live from AniList and TMDB beside MovieLens' newest release, neighbours for a title nobody has rated yet, and what is rising this week. Settings says when each source last updated.
- **Setup is three screens.** A non-technical person can install this and be watching something in under two minutes without reading documentation.

---

## 4. Explicit Non-Goals and Anti-Patterns

Derived directly from what the author dislikes in existing tools. Every phase should be checked against this list.

| Anti-pattern | Where it comes from | The rule |
|---|---|---|
| Bland, undesigned UI | Stremio | Every screen gets deliberate visual design. No default-styled components ship. |
| Search that only matches titles | Stremio | Search is semantic from Phase 5. "Slow films about loneliness" must work. |
| No discovery, no algorithm | Stremio | The recommender is Phases 15–18, not an afterthought. |
| Addon configuration hell | Stremio | Source setup is one paste-a-URL field with plain-language help. Never a raw JSON editor as the primary path. |
| Hostile setup, server concepts | Plex | No servers, no libraries-to-configure-before-use, no ports. It's a desktop app. It opens and works. |
| Content buried more than two levels deep | Netflix | Anything in the catalogue is reachable in ≤ 3 interactions from Home. Rails have "see all" that goes somewhere useful. |
| Quality withheld by platform/device | Netflix, Prime | Max available quality always, subject only to hardware and bandwidth. |
| Choosing a torrent from a list | Stremio | Never shown by default. The app decides. Expert panel is opt-in and hidden. |
| Manual subtitle offset fiddling | Everything | Subtitles are in sync on first frame or the pipeline failed. |
| Forced autoplay of trailers on hover | Netflix | Hover preview is muted, delayed, and disableable. Default to a still frame with motion on sustained hover. |
| Modal dialogs for routine actions | Everything | Prefer inline and non-blocking. |

---

## 5. Locked Technology Decisions

Do not revisit these without writing an ADR that explains what changed. They were chosen deliberately.

| Layer | Choice | Rationale |
|---|---|---|
| Shell | **Tauri v2** | ~10 MB binaries, native webview (no bundled Chromium), Rust backend, good Windows integration story. Meets the low-end-machine constraint in a way Electron cannot. |
| Backend | **Rust** (stable, edition 2021+) | Required for torrent engine performance and safe concurrency; strong CV signal. |
| Frontend | **React 18+ / TypeScript (strict)** | Largest ecosystem, most transferable skill, best fit for a rail-heavy media UI. |
| Build (FE) | **Vite** | Fast HMR, minimal config. |
| Styling | **Tailwind CSS + CSS custom properties for design tokens** | Tokens in CSS variables so theming and the design system stay honest; Tailwind for velocity. |
| State (FE) | **Zustand** for client state, **TanStack Query** for backend-derived state | Avoids Redux ceremony; Query handles caching/invalidation correctly, which matters enormously here. |
| Torrent engine | **librqbit** (in-process Rust), required and the **only streaming path**; a user's own **qBittorrent** optionally available as a bulk-download backend, **never bundled** (ADR-0029) | Sequential download and streaming support built in; no external process; full control over piece prioritisation, which is what makes instant playback possible. qBittorrent's sequential mode is not precise enough for the Phase 7 scheduler, so streaming cannot be delegated — but bulk throughput is a different bar, and talking to a client the user already runs converts a fight into a choice. Writing the client in Rust is also the safer option: a torrent client parses hostile input from untrusted peers, and memory-safety bugs there are remotely exploitable. |
| Player core | **libmpv** (embedded, custom UI drawn over it) | Plays everything, hardware decode (D3D11VA/NVDEC/QSV), frame-accurate seek, first-class ASS/SSA rendering, per-track audio and subtitle delay control. Used by Jellyfin and Stremio for the same reasons. |
| Database | **SQLite** via `sqlx`, WAL mode | Single file, portable, fast, zero setup — the whole database is one file you can copy, which is what makes §2.4's portability promise true. `sqlx` is a mature async Rust driver with a good migration story. **Not** chosen for its compile-time `query!` macros, which this project does not use (ADR-0026): SQLite gives them too little nullability information, so most columns would need hand-written `as "col!"` assertions, and dynamic SQL cannot use them at all. Schema drift is caught instead by a test that exercises every repository method against a freshly migrated database. |
| Full-text search | **SQLite FTS5** (BM25) | Built in, no extra dependency. |
| Vector search | **HNSW** (`hnsw_rs` or `instant-distance`), persisted to disk | Sub-millisecond ANN over the catalogue. |
| Embeddings | **ONNX Runtime** (`ort` crate) running a quantised sentence-transformer (`bge-small-en-v1.5` or `all-MiniLM-L6-v2`, INT8) | ~90 MB, CPU-viable, no API, no cost, works offline. |
| Audio/video processing | **FFmpeg** (bundled binaries or `ffmpeg-next` bindings) | Needed for VAD extraction, thumbnails, chapter detection, media probing. |
| Metadata | **TMDB** (primary), **AniList GraphQL** (anime), **IMDb datasets** + **MovieLens** (offline ingestion), **Fanart.tv** (optional artwork) | Hybrid offline index + live enrichment. |
| Testing | `cargo test` + `proptest` (Rust), Vitest + React Testing Library (frontend), custom eval harnesses (Section 12) | |
| CI | GitHub Actions on `windows-latest` | fmt, clippy `-D warnings`, test, build, eval harnesses. |
| Licence | **GPL-3.0** | Required by libmpv/FFmpeg linkage anyway; correct posture for this project. Source only — no compiled installers published. |

**Explicit non-choices:** no Electron, no bundled qBittorrent, no cloud LLM in the critical path, no external server component of any kind, no Docker.

---

## 6. Architecture

```
┌──────────────────────────────────────────────────────────────┐
│  React / TypeScript frontend (WebView2)                      │
│  Design system · Home/Films/TV/Watchlist/Live · Player chrome │
│  Zustand (UI state) · TanStack Query (server state)          │
└───────────────────────────┬──────────────────────────────────┘
                            │ Tauri IPC (typed commands + events)
┌───────────────────────────┴──────────────────────────────────┐
│  Rust core                                                    │
│                                                               │
│  ┌────────────┐ ┌─────────────┐ ┌──────────────┐             │
│  │ Catalogue  │ │   Search    │ │  Taste &     │             │
│  │ (metadata, │ │ (FTS5 +     │ │  Discovery   │             │
│  │  ingestion)│ │  HNSW +     │ │ (embeddings, │             │
│  │            │ │  fusion)    │ │  CF, bandit) │             │
│  └────────────┘ └─────────────┘ └──────────────┘             │
│                                                               │
│  ┌──────────────────────────────────────────────┐            │
│  │  Source Resolver (backend-agnostic)          │            │
│  │  ┌────────┐ ┌────────┐ ┌────────┐ ┌───────┐ │            │
│  │  │ Local  │ │ Addon  │ │ Debrid │ │ Direct│ │            │
│  │  │ files  │ │ (P2P)  │ │ (opt.) │ │ HTTP  │ │            │
│  │  └────────┘ └────────┘ └────────┘ └───────┘ │            │
│  └──────────────────────────────────────────────┘            │
│                                                               │
│  ┌────────────┐ ┌─────────────┐ ┌──────────────┐             │
│  │  Torrent   │ │  Playback   │ │  Subtitles   │             │
│  │  engine    │→│  (libmpv +  │←│  (embedded/  │             │
│  │ (librqbit) │ │ local HTTP) │ │  hash/align) │             │
│  └────────────┘ └─────────────┘ └──────────────┘             │
│                                                               │
│  ┌────────────┐ ┌─────────────┐ ┌──────────────┐             │
│  │  Local     │ │  Windows    │ │  Persistence │             │
│  │  library   │ │  platform   │ │  (SQLite,    │             │
│  │  (watch,   │ │ (shell, MTC,│ │   portable)  │             │
│  │   match)   │ │  assoc.)    │ │              │             │
│  └────────────┘ └─────────────┘ └──────────────┘             │
└──────────────────────────────────────────────────────────────┘
```

### 6.1 Central architectural principle: the Source Resolver

Everything the user can watch arrives through one interface:

```rust
#[async_trait]
pub trait SourceBackend: Send + Sync {
    fn id(&self) -> &str;
    fn capabilities(&self) -> BackendCapabilities;
    async fn find(&self, query: &MediaQuery) -> Result<Vec<SourceCandidate>>;
    async fn resolve(&self, candidate: &SourceCandidate) -> Result<PlayableStream>;
}
```

A local file, a P2P swarm, a debrid link, and a direct HTTP stream are all `SourceCandidate`s. The auto-selection engine (Phase 9) ranks candidates across *all* backends with one scoring function. This is why "your local copy appears next to the streaming options" works without special-casing, and why debrid can be added later as ~200 lines rather than a rewrite.

**This trait is defined in Phase 6 and must not be violated afterwards.** If something doesn't fit, change the trait deliberately with an ADR.

### 6.2 Media identity

One canonical `MediaItem` type from Phase 3, generic enough to represent a film, a TV episode, an anime season, and — later, without migration — a manga chapter. Identity is a stable internal ID with a set of external ID mappings (`tmdb`, `imdb`, `tvdb`, `anilist`, `mal`). Everything else in the system references the internal ID.

Anime specifically requires: absolute vs seasonal episode numbering reconciliation, romaji/English/native title variants, and sub/dub track awareness. Design for this in Phase 3 rather than patching it in Phase 12.

**On absolute numbering, specifically.** The schema stores both a seasonal and an absolute number per episode, and a per-source reconciliation table. **No free source publishes an absolute number** (ADR-0031): AniList publishes per-entry episode numbers, and an AniList entry is one cour, so its numbering restarts each season exactly where IMDb's does. Phase 4 therefore populates the seasonal numbering and leaves `absolute_number` NULL. It is filled in when a source that publishes one is added, or when Phase 12 makes each AniList season carry its own numbering rows — which turns the absolute number into something derivable from stored facts rather than computed from guesses. **It is never to be derived by cumulating episode counts across seasons**: cours split unevenly, recaps are numbered by some sources and not others, and specials interleave, so that arithmetic is wrong for exactly the long-running series the feature exists for. A confidently wrong number is worse than a NULL, because nothing downstream can tell it is wrong.

---

## 7. Repository Layout

```
sin-e-phile/
├─ SPEC.md                       # this document
├─ README.md                     # the portfolio front door
├─ LICENSE                       # GPL-3.0
├─ CHANGELOG.md
├─ CONTRIBUTING.md
├─ PROJECT_STATE.json            # machine-readable resume state
├─ PROGRESS.md                   # human-readable progress
├─ SESSION_LOG.md                # append-only session history
├─ .github/
│  ├─ workflows/ci.yml
│  ├─ ISSUE_TEMPLATE/
│  └─ pull_request_template.md
├─ docs/
│  ├─ HOW_IT_WORKS.md            # plain-English system explanation (for the author)
│  ├─ ARCHITECTURE.md            # diagrams, module boundaries, data flow
│  ├─ GLOSSARY.md
│  ├─ INTERVIEW_PREP.md
│  ├─ SETUP.md                   # prerequisites, API keys, build
│  ├─ RISKS.md                   # the Appendix D risk register, with triggers
│  ├─ DECISIONS_PENDING.md       # deliberately deferred decisions
│  ├─ PERFORMANCE.md             # every budget, current measurement, how achieved
│  ├─ MANUAL_TESTS.md            # the manual test plan (§12.3)
│  ├─ adr/                       # 0001-record-architecture-decisions.md, ...
│  ├─ phases/                    # phase-NN-<slug>.md — spec + retrospective per phase
│  ├─ learning/                  # phase-NN-notes.md — the author's explainers
│  ├─ specs/                     # addon-protocol.md, scoring-model.md, ...
│  ├─ case-studies/              # long-form write-ups for the portfolio
│  └─ schemas/                   # project-state.schema.json, addon-manifest.schema.json
├─ src-tauri/                    # Rust
│  ├─ Cargo.toml
│  └─ src/
│     ├─ main.rs
│     ├─ commands/               # Tauri IPC surface (thin — no logic here)
│     ├─ catalogue/
│     ├─ search/
│     ├─ taste/
│     ├─ discovery/
│     ├─ sources/                # resolver + backends
│     ├─ torrent/
│     ├─ playback/
│     ├─ subtitles/
│     ├─ library/                # local files
│     ├─ platform/               # Windows-specific
│     ├─ persistence/
│     └─ tiers.rs                # hardware capability detection
├─ src/                          # React
│  ├─ design-system/             # tokens, primitives, Storybook-ish gallery
│  ├─ features/                  # home, films, tv, watchlist, live, player, search,
│  │                             # downloads, settings
│  ├─ lib/                       # ipc client (typed), hooks, utils
│  └─ app/
├─ crates/                       # extracted reusable crates
│  ├─ filename-parser/
│  ├─ subtitle-align/
│  └─ source-protocol/           # published spec + types for addon authors
├─ tools/
│  ├─ ingest/                    # offline dataset ingestion pipeline
│  ├─ eval/                      # evaluation harness runners
│  ├─ guard/                     # posture guard (§12.5) — Python, stdlib only
│  └─ doctor/                    # prerequisite checker (Phase 0) — Python, stdlib only
├─ .githooks/                    # tracked hooks, activated via core.hooksPath
├─ spikes/                       # throwaway de-risking spikes (Phase 1)
└─ fixtures/                     # test corpora (see Section 12)
```

Extracting `filename-parser`, `subtitle-align`, and `source-protocol` into standalone crates is deliberate: they are self-contained, testable, genuinely reusable, and they make the repository read as engineering rather than as one large application blob.

---

## 8. Hardware Capability Tiers

Detect on first run, store in config, allow manual override in settings. Re-detect if hardware changes.

| Tier | Detection | Enabled |
|---|---|---|
| **Tier 0 — Modest** | < 8 GB RAM, or no hardware video decode, or ≤ 2 physical cores | Full core experience. Software decode fallback, capped to 1080p by default (user-overridable). **Catalogue document embeddings** precomputed and downloaded, never computed on device — but queries *are* embedded on device, see below. No face recognition. No local VAD subtitle alignment (hash-match and duration heuristics only). Reduced hover previews, no background blur effects, virtualised rails with smaller windows. |
| **Tier 1 — Standard** | 8–16 GB RAM, hardware decode present, ≥ 4 cores | Everything in Tier 0, plus on-device embedding of new items, VAD-based subtitle alignment, up to 4K playback, full motion design, intro/credit detection. |
| **Tier 2 — Capable** | ≥ 16 GB RAM, discrete GPU or strong iGPU, ≥ 6 cores | Everything, plus face recognition in the pause overlay, optional Whisper-based subtitle generation and alignment, background pre-embedding of the catalogue, higher-quality ANN parameters. |

**Documents versus queries — the Tier 0 embedding rule stated precisely** (ADR-0015). *Tier 0 never embeds catalogue documents on device. Tier 0 does embed one short query per search.* **A launch's batch is not the catalogue** (ADR-0054): every tier, Tier 0 included, embeds the core titles the published meaning file does not hold (what a refresh added, and what had no synopsis when the file was made), most-voted first, capped at 2,000 a launch and run while idle, so search by meaning and the recommender stay current. The asymmetry is scale, not kind: embedding the catalogue is hundreds of thousands of forward passes over long composed documents, which is what this rule protects a weak machine from; embedding a query is a single forward pass over roughly 30 tokens. They differ by five or six orders of magnitude. ONNX Runtime is therefore required at runtime on **all** tiers, and `tiers.rs` gates only whether *document* embedding is permitted. Phase 1 Spike C must measure query-embedding latency specifically, the §2.3 80 ms p95 search budget is measured *including* it, and a Spike C p95 above ~30 ms escalates under §10.9 rather than widening the budget.

**Rules:**
- Tier gating is a single module (`tiers.rs`) exposing `Capability::FaceRecognition`, `Capability::LocalEmbedding`, etc. No feature checks hardware directly.
- Every tier-gated feature must degrade to a *good* alternative, never to a broken or empty one. Face recognition off → the overlay shows the full cast list, beautifully. VAD alignment off → hash match plus manual nudge, and the nudge is remembered per file.
- The Settings screen shows the detected tier and exactly which features it enables, in plain language. This is a nice UI moment, not an apology.
- Performance budgets in Section 2.3 are enforced against Tier 0.

---

## 9. Design System — "Charcoal & Oxblood"

Phase 2 builds this properly. **Read §9.0 before anything else in this section:**
the palette and type below serve a direction, and the direction is the part that
must not be compromised.

### 9.0 The direction, and the test it must pass

**References, in order of influence.** MUBI leads.

| | What to take |
|---|---|
| **MUBI** | Near-black ground, full-bleed film stills, enormous breathing room, almost no chrome, magazine-like layout, tiny uppercase metadata labels. **The page should feel edited, not generated.** |
| **Spotify** | Aggressive weight contrast. Very heavy headings against very quiet metadata, tight tracking on large type. Hierarchy readable from across a room. |
| **Criterion Channel** | The feeling of a curated collection — numbered, catalogued, cared for. Editorial serif used sparingly for titles. |
| **Netflix** | **Mechanics only**: rails, hover behaviour, the billboard hero. Take none of its visual language — **except the white focus ring**, the author's explicit choice for the TV feel (ADR-0042). |

The target is an application that feels like every media need can be met, and met
tastefully. **Premium means considered, not decorated.**

#### It must not look AI-generated

A first-class requirement, not a preference. The design system is **audited against
this checklist**, and a component that fails it is a defect regardless of how clean
it looks.

**Banned, no exceptions:**

- Purple, violet or indigo anywhere in the palette
- Glassmorphism, decorative `backdrop-blur`, glow or bloom
- Gradient text, gradient buttons, gradient anything as decoration
- Emoji as icons or in UI copy
- Bento-box grids
- Drop shadows as the primary depth cue
- Tailwind's default palette values (`slate`, `zinc`, `indigo`, …)
- **Inter — or any neutral UI sans — used as the DISPLAY face.** The single biggest tell.
- **Uniform rounding.** At most **two** radius values in the entire system, and at
  least one must be `0` or `2px`.
- **Uniform sizing.** If every card is the same size and every gap is the same, it
  reads as generated. Build deliberate irregularity.

**One scoped exception — the focus effect** (ADR-0042). The focused element alone may
have a tight oxblood halo, a lift shadow, a specular sheen and a 3D tilt, because a
viewer across the room must find it instantly and the author chose the Apple TV feel.
It lives in one component, `src/design-system/focus/`, and **nowhere else**; the design
lint enforces the boundary. Everything above still applies to every other pixel.

**Required instead:**

- Depth from **surface value and 1px lines**, never shadows
- A real display typeface, used large, with tight tracking
- Small uppercase metadata labels with **wide** tracking — the MUBI tell
- **Artwork carries all the colour**; chrome stays near-neutral
- Asymmetry and editorial layout — aligned to a grid, not identical within it
- Idiosyncratic details: rule lines, spine numbers, small caps, a deliberate quirk
  a template would not have

#### The test

> **Would this screenshot pass as a MUBI or Criterion screen?**
>
> If it would pass as a generic dark SaaS dashboard, it has failed — regardless of
> how clean it is.

Apply it to every screen before calling it done.

### 9.1 Colour

Near-black and neutral. The greys are **warm** (R ≥ G ≥ B), because the ink is a
warm cream and a cool grey ground fights it — that mismatch is a large part of why
a palette reads as generic.

The steps are **deliberately non-linear**: a large jump from ground to surface, then
small ones. Elevation is therefore rare and means something, rather than being a
gentle ramp every panel sits somewhere on.

```css
:root {
  /* Ground — true black behind artwork, so stills sit on nothing */
  --void:            #000000;  /* player letterbox, behind full-bleed stills */
  --base:            #0A0A0A;  /* app background */
  --surface:         #141312;  /* cards, rails, panels */
  --raised:          #1F1D1B;  /* hover, elevated cards */
  --overlay:         #262421;  /* menus, popovers */
  --scrim:           rgba(0,0,0,0.86);

  /* Line — depth comes from these, not from shadows */
  --line-subtle:     #1C1A18;
  --line:            #2C2926;
  --line-strong:     #423E39;

  /* Type — warm cream, never pure white */
  --ink:             #F5F2ED;
  --ink-muted:       #9A948C;
  --ink-faint:       #6B655D;

  /* Accent — oxblood, kept: see the note below */
  --oxblood:         #8E2B34;
  --oxblood-hover:   #A6333E;
  --oxblood-bright:  #C4434F;  /* focus halo, active state, progress */
  --oxblood-deep:    #4E171C;  /* pressed, deep fills */
  --oxblood-wash:    rgba(142,43,52,0.16);

  /* Focus (ADR-0042) — the one pure white in the system, used only for the ring */
  --focus-ring:      #FFFFFF;

  /* Semantic — deliberately distinct from oxblood */
  --success:         #4E7A5C;
  --warning:         #B8873F;
  --danger:          #D9503F;   /* vermilion, clearly hotter than oxblood */
  --info:            #5A7A8C;
}
```

**Why oxblood stays.** It is not a technology colour. It reads as cinema — velvet,
Criterion's spine red, a curtain — and it is the one element that stops a near-black
neutral palette from being anonymous. The revision raises its chroma slightly so it
separates from a warmer ground.

**Colour rules:**

- Oxblood is for *intent*: the play button, the focus halo, progress, the active nav
  item, continue-watching markers. **Never decorative, never a large fill.**
- **Posters and stills are the colour in this app.** The chrome recedes. If a screen
  looks colourful, the artwork is doing it.
- `--danger` and `--oxblood` must never appear adjacent. Destructive actions use
  `--danger` with a text label, never colour alone.
- Verify every text/background pair at WCAG AA (4.5:1 body, 3:1 large).
  `--ink-faint` on `--surface` is the one to watch — **check it**.
- Poster cards get a 1px `--line-subtle` border so light artwork does not bleed into
  the surface. **No shadow.**

### 9.2 Type

Type is most of this design. MUBI and Spotify both use commercial faces (a Söhne-like
grotesque; Circular), so the equivalents here must be **free and self-hostable**.

- **Display** — a grotesque with real character, used **large with tight tracking**
  (−0.02 to −0.04em). Candidates evaluated in Phase 2: Bricolage Grotesque, Archivo,
  Instrument Sans, Geist, Space Grotesk.
- **Editorial** — a serif for film titles and pull quotes, used **sparingly**:
  Instrument Serif or Newsreader.
- **UI and metadata only** — Inter or Geist. **Never the display face** (§9.0).
- **Mono** — JetBrains Mono, for technical panels, the expert source view and logs.
- Scale: 12 / 13 / 14 / 16 / 20 / 26 / 34 / 46 / 62 / 84. Display sizes take tighter
  tracking; small uppercase labels take **+0.12 to +0.16em**, which is the MUBI tell.
- **Ship font files locally. No network font requests, ever.**

### 9.3 Motion

- Standard transition: 180 ms, `cubic-bezier(0.32, 0.72, 0, 1)`.
- Poster hover: scale 1.045, 220 ms, with a 400 ms dwell before any preview begins.
- Rail scroll: native momentum, snap to card edges, never a jump-by-page carousel.
- Player chrome: fades in 120 ms, out 400 ms after 2.5 s idle.
- **Player chrome during playback is a solid, opaque panel with a hard edge**
  (ADR-0020). No gradient scrim beneath it and no blur-behind. This is a platform
  constraint made into a deliberate design: on Windows a native video surface always
  paints above the webview, so the chrome is *cut out* of the video window
  (`SetWindowRgn`) rather than composited over it — and a window region is binary, so
  there is no per-pixel alpha through the hole. Rounded corners are permitted **only
  with a matching rounded region**: the hole and the opaque chrome must be the same
  shape, because any part of a hole the chrome does not paint shows the desktop
  through the transparent window. **A crisp opaque panel suits this brief anyway.**
  The **pause overlay is exempt** and keeps its dim and blur — it composites over a
  captured still frame, where everything is HTML (ADR-0021).
- **Focus motion** (ADR-0042): the ring glides between targets and rows scroll to keep
  the focused tile in view, on a critically damped spring of about 200 ms — alive, never
  bouncing. A focused tile grows to 1.06 and lifts; a thumb resting on the left stick
  tilts it up to 6° with a sheen that follows; holding A presses it to 0.97×. These
  replace the poster hover above when a pad or keyboard has focus.
- `prefers-reduced-motion` disables all scale, tilt, sheen and parallax, and the ring
  stops gliding; opacity fades stay, at 100 ms.

### 9.4 Layout

- 8px base grid. **Card sizes are deliberately not uniform** (§9.0): a rail mixes
  sizes by editorial weight rather than repeating one tile.
- Rails: 24px gutters, cards 200×300 (film) / 320×180 (episode, landscape) as the
  *base* sizes, with featured items larger.
- Content max-width 1680px, centred, with rails bleeding to the viewport edge.
- **The masthead** (ADR-0037), replacing the left nav rail: one 56px bar, `--void`, 1px
  `--line-subtle` rule beneath, solid always (no transparency, no blur). It is the title
  bar too; its empty space is the drag region. Left: the wordmark. Then the five
  destinations as **words, not icons**, in Inter 13px `--ink-muted`; the active one is
  `--ink` with a 2px `--oxblood-bright` underline on the bar's rule. Right: a labelled
  **Search** button with its `/` hint, Downloads, Settings, profile, window controls. It
  must fit at the 1024×640 minimum window with nothing collapsed.
- **The 96px index column** (ADR-0024) runs down the left of every content surface. With
  no sidebar, it is the page's left edge: spine numbers and a hairline rule.
- **Generous vertical rhythm.** Breathing room is the MUBI signal and the easiest
  thing to lose to density. When in doubt, more space.
- **Every interactive element has a visible focus ring: 3px `--focus-ring` white, a 2px
  gap, a dark hairline outside it, and a tight `--oxblood-bright` halo** (ADR-0042) — the
  Netflix-on-Xbox rectangle, readable across a room and on light artwork. Keyboard and
  controller share it; mouse users see none. Full keyboard navigation is a Phase 2
  requirement, not a Phase 28 retrofit.
- **An Xbox controller is a remote** (ADR-0041). Over Bluetooth, the wireless adapter or
  USB, a controller drives the same focus system as the keyboard through the WebView's
  Gamepad API: D-pad and left stick move focus, A selects, B goes back, LB/RB change
  destination, and the player maps play/pause, seek and the subtitle and audio menus to
  the face buttons and triggers. When the last input came from a controller, the app is
  in **TV mode** (ADR-0042): 125% scale inside a 5% TV-safe margin, a button-hints
  footer, quiet navigation ticks and a light rumble on select (both on by default, both
  switchable), and the View button toggles full screen (entered on picking the pad up,
  unless turned off). Built in Phase 8 with an on-screen keyboard; the TV focus language
  in Phase 9; the whole-app audit in Phase 19.
- **`PosterCard` has a designed artwork-free state** (ADR-0013): a typographic
  title card, not a grey rectangle. Given this brief it should be genuinely
  beautiful — for a film app a typographic card is arguably the better default.

## 10. Session Protocol and State Management

This section governs how Claude Code operates. It matters more than any individual phase.

### 10.1 The three state files

**`PROJECT_STATE.json`** — the machine-readable truth. Schema in `docs/schemas/project-state.schema.json`.

```jsonc
{
  "spec_version": "1.0.0",
  "project": "sin-e-phile",
  "last_updated": "2026-08-29T14:22:10Z",
  "sessions_completed": 12,
  "current_phase": {
    "number": 7,
    "slug": "torrent-engine",
    "status": "in_progress",          // not_started | in_progress | blocked | awaiting_review | complete
    "branch": "phase/07-torrent-engine",
    "started_at": "2026-08-29T09:00:00Z",
    "subtasks": [
      { "id": "7.1", "text": "librqbit integration + magnet parsing", "status": "complete", "commit": "a1b2c3d" },
      { "id": "7.2", "text": "Sequential piece prioritisation", "status": "in_progress", "commit": null },
      { "id": "7.3", "text": "Local HTTP range server", "status": "not_started", "commit": null }
    ],
    "exit_criteria": [
      { "id": "E1", "text": "Playback starts < 8s on a healthy swarm", "met": false, "evidence": null },
      { "id": "E2", "text": "Seeking to an undownloaded region re-prioritises within 2s", "met": false, "evidence": null }
    ]
  },
  "phases": [ /* one summary object per phase, 0..27, with status + completion commit */ ],
  "next_action": "Implement piece prioritisation window in src-tauri/src/torrent/scheduler.rs; the deadline-based algorithm is described in docs/specs/streaming-scheduler.md",
  "blockers": [
    { "id": "B3", "raised": "2026-08-29T13:00:00Z", "needs_user": true,
      "description": "Need a TMDB API key in .env before Phase 4 integration tests can run." }
  ],
  "decisions_pending": [],
  "adrs": [ { "id": "0007", "title": "Use librqbit over libtorrent FFI", "date": "2026-08-20" } ],
  "environment": {
    "rust_version": "1.8x.x",
    "node_version": "2x.x.x",
    "verified_at": "2026-08-29T09:02:00Z",
    "configured_services": ["tmdb"]
  },
  "known_debt": [
    { "id": "D2", "text": "Metadata cache eviction is naive LRU; revisit in Phase 22", "phase_raised": 4 }
  ]
}
```

**`PROGRESS.md`** — the human view. A phase checklist with checkboxes, a "where we are right now" paragraph, and a "what's next" line. Regenerated from `PROJECT_STATE.json` at the end of every session so the two can never disagree.

**`SESSION_LOG.md`** — append-only. One entry per session: date, phase, what was attempted, what was completed, what was learned, what broke, what the next session should do first. Never edit past entries.

### 10.2 Session start ritual — mandatory, every session

1. **Read two files** (ADR-0028): `PROJECT_STATE.json`, and the current phase document it names — `docs/phases/phase-NN-<slug>.md`, generated from §15 by `tools/phasedoc/generate.py`. That is the reading list. `CLAUDE.md` loads automatically and carries the standing rules, so **do not re-read `SPEC.md` end to end**, and do not hunt across four sources. Read a `SPEC.md` section only when the work actually touches it — or on a cold resume (§10.11), which keeps its fuller reading list. `/next` performs this ritual; `/unstuck` rebuilds it from disk after a compaction or a crash. See `docs/COMMANDS.md`.
2. **Verify state against reality**: run `git status`, `git log --oneline -10`, `cargo test`, `npm test`. If the repository disagrees with `PROJECT_STATE.json`, **the repository is right**. Correct the state file, and record the discrepancy in `SESSION_LOG.md`.
3. Report to the author in **five lines or fewer**: current phase, what's done, what's next, blockers, anything needing a decision. Do not restate the spec back. Findings are bullets, not tables. Prose is for when something genuinely needs arguing (ADR-0016).
4. If there are blockers with `needs_user: true`, raise them *before* planning.
5. Produce a plan for this session, write it into the phase document and `PROJECT_STATE.json`, and **start** (ADR-0040). The plan is not waited on; a decision in ADR-0040's reserved list is the only thing that stops work for the author.

### 10.3 Session end ritual — mandatory, every session

Never end a session without all of these:

1. All tests pass, or failing tests are explicitly recorded as a blocker with an explanation.
2. `cargo fmt`, `cargo clippy -- -D warnings`, and frontend lint are clean.
3. `PROJECT_STATE.json` updated: subtask statuses, exit criteria evidence, `next_action` written as an unambiguous instruction to the next session (not "continue the torrent engine" — "implement `SubtitleAligner::estimate_framerate_scale` in `crates/subtitle-align/src/lib.rs`; the correlation approach is described in `docs/specs/subtitle-alignment.md` §3").
4. `PROGRESS.md` regenerated.
5. `SESSION_LOG.md` entry appended.
6. Docs for anything built this session written (Section 11).
7. Learning note updated (Section 13).
8. Everything committed and pushed.

### 10.4 Mid-session state discipline

State is updated **after each completed subtask**, not only at session end. A session can be interrupted at any moment — a crash, a closed laptop, an exhausted context window. The state file must never be more than one subtask stale.

### 10.5 Branching and commits

- One branch per phase: `phase/NN-slug`.
- Conventional commits: `feat(torrent): implement sequential piece scheduler`, `docs(adr): record librqbit decision`, `test(subtitles): add misalignment fixture corpus`.
- Merge to `main` only when the phase's exit criteria are all met and evidenced, or carried under ADR-0036. Claude Code merges with `--no-ff` and a summary body listing what landed, once CI is green on the branch and the regression check (§10.12) shows no earlier number moved (ADR-0040).
- **Before every push**, locally: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace`, `npm run lint`, `npm test`, `npm run build`, the posture guard, and both secret scans — gitleaks over the full history included, because CI runs it.
- Tag each phase completion: `phase-07`.
- `main` must always build and run. If it doesn't, that is the highest-priority bug.

### 10.6 Scope discipline

Each phase has a defined scope. When something desirable but out-of-scope surfaces:

- If it's a bug in previously completed work → fix it now, note it in the session log.
- If it's a new feature idea → add it to `known_debt` or open a GitHub issue, and move on.
- If it's a genuine blocker requiring an architectural change → write an ADR, amend the spec if needed, and proceed (ADR-0040); stop for the author only if the change is in ADR-0040's reserved list.

Do not silently expand a phase. A phase that grows by 60% is a phase whose exit criteria stop meaning anything.

### 10.7 Session Zero Instruction

> Paste this to start the very first Claude Code session:
>
> "Read `SPEC.md` in full before doing anything. It is the complete specification for this project and it governs every session. Then execute Phase 0 exactly as specified in Section 15, including creating `PROJECT_STATE.json`, `PROGRESS.md`, and `SESSION_LOG.md`. Before you write any code, confirm back to me: the locked technology decisions, the legal posture in Section 2.1, and your understanding of the session protocol in Section 10. Then plan Phase 0 and wait for my approval."
>
> Every subsequent session: **"Read `SPEC.md`, then run the session start ritual in Section 10.2."**

### 10.8 The evidence standard

An exit criterion is met when there is an **artefact**, not an opinion. `PROJECT_STATE.json`'s `evidence` field must contain one of:

- a test name that passes (`torrent::scheduler::tests::maintains_buffer_under_bandwidth_floor`)
- a measured number with the command that produced it (`p95 = 61ms — cargo run -p eval -- search --report`)
- a file path to a produced artefact (`docs/specs/streaming-scheduler.md`, `fixtures/filenames/` — 512 cases)
- a commit SHA implementing a specific, verifiable thing
- an explicit `manual: <what the author did and observed>` for criteria only a human can judge

**Never** prose like "implemented and working", "tested manually", "looks good", or "should be fine". If evidence cannot be produced, the criterion is **not met** — say so and explain what is blocking it.

Marking a criterion met without evidence is the single most damaging thing that can happen to this project, because it destroys the ability of any future session to trust the state file. Treat it as a correctness bug.

### 10.9 The stuck rule and escalation

Claude Code will get stuck. libmpv will not embed. A crate will not build. A test will fail for reasons that make no sense. The failure mode to avoid is burning an entire session on it.

**After three genuinely distinct attempts at the same problem, stop.** Not three variations of the same idea — three different approaches. Then:

1. Write the problem into `PROJECT_STATE.json` as a blocker with `needs_user: true`, including what was tried and what happened each time.
2. Present the author with the actual options, honestly costed: a different library, a different approach, deferring this to a later phase, or cutting the requirement.
3. Recommend one and say why.
4. **Take the recommended option and continue** (ADR-0040) — usually carrying the criterion to a named phase (ADR-0036) or working another phase meanwhile. Stop and wait only if every option is in ADR-0040's reserved list.

If a blocker will take more than a session to resolve, propose reordering — work a later independent phase while the blocker is thought about. Sitting stuck is worse than working out of order.

Equally: if something turns out to be much easier than expected, say so. Do not pad a phase to feel proportionate.

### 10.10 The understanding gate is active, not passive

**The gate fires at tier boundaries, not every phase** (ADR-0016): the end of Phase 8, the end of Phase 19, the end of whatever tier the author stops at, and whenever the author asks for it. At those points Claude Code **asks the five self-check questions** from the relevant learning notes, in the chat — and **development continues while they are answered** (ADR-0040). A weak answer creates a task (rewrite the note, simplify the code), not a stop.

Every phase still *writes* its five questions (§13.2). They accumulate unasked until a gate, which is what makes a gate meaningful rather than a formality.

- If the author answers them well → the phase is done.
- If they struggle on one → re-explain that concept, in a different way, and update the learning note. That note failed; fix it.
- If they struggle on most → the code is too complex or too fast. Say so directly, and propose either simplifying the implementation or splitting the phase.

The author explicitly asked to keep up with everything. Honouring that means being willing to say "I think we went too fast here, let's slow down" — which is more useful than a green checkmark.

Do not accept "yeah I get it" as an answer. Ask them to explain it back.

### 10.11 Cold resume — returning after a long gap

If `PROJECT_STATE.json`'s `last_updated` is more than **14 days** old, run the extended ritual instead of the normal one:

1. The full session start ritual (§10.2).
2. Read the last **five** `SESSION_LOG.md` entries, not two.
3. Read every ADR written since the last completed phase.
4. Run the full test suite *and* every eval harness, and report the numbers against the last recorded ones — dependency drift and rot are real.
5. `cargo update --dry-run` / `npm outdated` and report anything that has moved significantly.
6. Give the author a **re-orientation briefing**: where the project stands, what the current phase is trying to achieve, what the last few sessions did, and what they were about to do next. Assume they have forgotten everything, because they have.
7. Only then plan.

### 10.12 Regression policy

The suite only grows. Every phase's tests keep running in every later phase.

Before merging any phase branch: the **full** test suite and **every** eval harness must run, and the results are compared against the previous phase's recorded numbers in `docs/PERFORMANCE.md` and the eval reports. A regression in a metric from an earlier phase blocks the merge, exactly as a failing test does.

This matters most for the eval harnesses, which measure quality rather than correctness. A refactor in Phase 19 that quietly drops search nDCG from 0.78 to 0.61 would otherwise never be noticed.

---

## 11. Documentation Requirements

Documentation is written *as the code is written*, never retrofitted.

### 11.1 Per-phase, always

Lean by default (ADR-0016). Per phase, only:

- **The phase retrospective folds into the `SESSION_LOG.md` entry** — what was built, what deviated and why, what was harder than expected, what debt was incurred. **No separate `docs/phases/` file.**
- `docs/learning/phase-NN-notes.md` — the lean four-section note (§13.2).
- **`docs/eval-results.md` — every eval-harness metric and performance measurement, appended the moment it is produced.** Not deferrable; see below.
- A 2–3 sentence stub appended to `docs/HOW_IT_WORKS.md`, and raw one-line entries appended to `docs/GLOSSARY.md`. Prose write-up is deferred.
- `docs/specs/*.md` algorithm specifications where the phase produces one. These are **build inputs**, not learning material, and are written in full.
- ADRs for every non-obvious decision (§11.2), terse.

**Deferred to Phase 28 or a tier boundary:** all five case studies, `INTERVIEW_PREP.md`, and the prose expansion of `HOW_IT_WORKS.md` and `GLOSSARY.md`.

**The exception that is never deferred — numbers.** Every eval-harness run and every performance measurement is recorded in `docs/eval-results.md` **at the moment it is produced**: metric, value, date, commit, and the command that produced it. Numbers cannot be reconstructed after the fact, and the regression policy (§10.12) is worthless without them. A measurement not written down is a measurement that did not happen.

### 11.2 ADRs

Every non-obvious decision gets an ADR in `docs/adr/NNNN-title.md`: Context / Decision / Consequences / Alternatives Considered. Write it *at the moment of deciding*, not later — a reconstructed ADR records the justification rather than the reasoning, which is the half worth having.

**Terse: bullets, roughly 15 lines** (ADR-0016). ADRs are mandatory and are not what gets cut; length is. The Alternatives section is the one that must never be empty — if nothing was genuinely rejected, there was no decision.

An ADR is required for: choosing between libraries, designing a public interface, choosing an algorithm where alternatives exist, any performance trade-off, and any deviation from this spec.

Seed ADRs to write in Phase 0, documenting decisions already made here: Tauri over Electron; librqbit over libtorrent; libmpv over libVLC; SQLite + FTS5 + HNSW over a vector database; ships-empty source posture; GPL-3.0 and the dependency licence audit; portable-by-default storage.

### 11.3 The README

The README is the single most-read file in the repository and the first thing an employer sees. It must contain, in this order:

1. A one-line description and a hero screenshot.
2. A demo GIF showing search → play → subtitle sync, under 15 seconds.
3. **What makes it interesting** — three or four paragraphs on the genuinely hard problems solved: the discovery engine, hybrid semantic search, the streaming torrent scheduler, subtitle auto-alignment, multi-signal local file identification. This section is the pitch. Write it well.
4. Architecture diagram.
5. Feature list, honestly scoped to what actually works today.
6. Screenshots of Home, a detail page, the player with the pause overlay, and the local library review queue.
7. Build instructions that actually work on a clean machine.
8. A clear statement of the legal posture: this ships no content sources; it is a media engine.
9. Tech stack, licence, acknowledgements.

The README is updated at the end of every phase that changes what the app can do. It is never allowed to over-claim.

### 11.4 Case studies

From Phase 17 onward, each major subsystem gets a long-form write-up in `docs/case-studies/`: the problem, the approaches considered, the approach taken, the maths or algorithm explained accessibly, the evaluation results with numbers, and what would be done differently. Target: 1,200–2,000 words each, with diagrams.

Priority case studies: the discovery engine; hybrid semantic search; the streaming torrent scheduler; subtitle auto-alignment; source scoring and selection.

These are the artefacts to link directly in job applications.

---

## 12. Testing and Evaluation

### 12.1 Unit and integration tests

Required for all pure logic: filename parsing, source scoring, subtitle alignment maths, recommender ranking, episode-number reconciliation, tier detection, bandit arm selection. Use `proptest` for parsers and scorers — property tests catch the cases hand-written tests miss.

Integration tests for: the torrent → HTTP server → player pipeline, library scanning end-to-end, database migrations forward and backward, IPC command surface.

Frontend: component tests for the design system primitives, hooks tests for anything with real logic. Do not chase coverage on presentational components.

### 12.2 Evaluation harnesses — the distinguishing feature

Four harnesses live in `tools/eval/`, run in CI, and report metrics that get tracked over time in `docs/case-studies/`. **These are what make this project read as engineering rather than assembly.**

| Harness | Corpus | Metric | Target |
|---|---|---|---|
| **Filename identification** | `fixtures/filenames/` — 500+ real-world messy filenames with hand-labelled correct answers, including deliberate ambiguities (`The.Batman` 1989 vs 2022, anime absolute numbering, scene-release garbage, multi-episode files, foreign titles) | Top-1 accuracy; false-confident rate (wrong answer above threshold) | > 95% top-1; < 1% false-confident |
| **Subtitle alignment** | `fixtures/subtitles/` — subtitle files deliberately offset by known amounts, framerate-scaled (23.976↔25), and with inserted/removed intro segments, paired with audio VAD traces | % of files aligned to within 150 ms | > 90% |
| **Search relevance** | `fixtures/search/` — 100+ queries with hand-graded relevant results, including semantic queries ("slow films about grief that aren't depressing"), lookalike queries ("like Wong Kar-wai but Korean"), and exact-title queries | nDCG@10; exact-title top-1 rate | nDCG@10 > 0.75; exact-title top-1 = 100% |
| **Recommender quality** | Held-out split of a public ratings dataset, plus a synthetic cinephile profile | Recall@20, catalogue coverage, intra-list diversity, novelty (mean inverse popularity) | Recall@20 beats a popularity baseline by > 40% **relative** (ratio, not percentage points); coverage > 15% of catalogue |

Building these corpora is real work and it is worth it. Phase 12, 10, 5, and 17 each include their corpus as a deliverable.

### 12.3 Manual test plan

`docs/MANUAL_TESTS.md`: a checklist for the things automation can't cover — playback quality, subtitle rendering fidelity, UI responsiveness under load, the feel of the discovery rails. Run it before merging any phase that touches playback or UI.

### 12.4 CI

GitHub Actions on `windows-latest`, on every push and PR:
`cargo fmt --check` → `cargo clippy -- -D warnings` → `cargo test` → `npm run lint` → `npm run test` → `npm run build` → `cargo tauri build` (compile only) → **posture guard** (§12.5) → **secret scan** (§12.6) → eval harnesses (from the phase they exist) → publish eval metrics as a job summary.

### 12.5 The posture guard — automated enforcement of §2.1

A human rule that must hold across 29 phases and dozens of sessions will eventually be broken by accident. So automate it.

`tools/guard/` contains a Python 3.12 script (ADR-0012), run in CI on every push and as a pre-commit hook, that fails the build on the findings below. It uses **two matchers with deliberately different visibility properties** (ADR-0009), plus an **allowlist** (ADR-0010).

**Matcher 1 — structural patterns, in plaintext.** These describe the *shape* of forbidden content without naming any instance of it, so they are safe to commit in the clear, and they generalise to sites nobody has thought of:

- `magnet:?xt=urn:btih:` URIs
- bare 40-character hex and 32-character base32 infohashes, outside clearly-marked legal test fixtures
- `/announce` and `/scrape` URL path shapes
- HTTP(S) URLs ending in `.torrent`
- configuration keys shaped like `default_source_url`, `default_indexer`, or `default_catalogue_url` carrying any non-empty value

This matcher does the majority of the real work.

**Matcher 2 — a hashed exact-token denylist.** `tools/guard/denylist.txt` stores `SHA-256(salt || normalised_token)` in hex, one per line, with the salt committed alongside in `tools/guard/denylist.salt`. Plaintext site names are **never** written to this repository, because doing so would itself violate §2.1. Entries are added via `tools/guard/add_token.py`, which reads from stdin without echoing.

This is **hygiene, not security.** A committed salt is brute-forceable by anyone determined. The threat model is accidental plaintext and casual discovery — a grep of the tree, a code search, a reader scrolling the file list — and against that it is fully effective. It is not protection against a motivated adversary and must never be described as such. Its accepted cost is that it matches **exact tokens only**: no substring, fuzzy, or homoglyph matching, because those require the plaintext it deliberately does not hold.

**The allowlist.** `tools/guard/allowlist.txt` enumerates every content or metadata source domain permitted to appear in shipped code, config, or documentation — the Internet Archive, TMDB, AniList, Jikan, OpenSubtitles, Fanart.tv, Trakt, MovieLens/GroupLens, and the IMDb datasets — each with an inline justification. It covers *content and metadata sources only*; general development infrastructure (`crates.io`, `npmjs.com`, `github.com` and similar) is out of scope. **Adding a line requires an ADR**, stating what the source is, why it is unambiguously legal, and whether it ships enabled or opt-in. The allowlist is the easiest place for the §2.1 posture to erode quietly, so its diffs get reviewed specifically.

**Test vectors and examples use RFC 2606 reserved domains.** Every guard self-test, denylist test case, and documentation example uses `.invalid`, `.test`, `.example`, or `example.com`. A string like `notarealindexer.invalid` is *provably* not a real site, so the guard can be proven to fire without a real forbidden string ever entering the repository or its history. Any example URL that is neither on a reserved TLD nor on the allowlist is itself a finding.

The guard also scans **commit history**, not just the working tree, so a mistake that was committed and then removed is still caught. History scanning runs in CI (which checks out with `fetch-depth: 0`); the pre-commit hook scans staged content only, because a hook whose cost grows with repository age is a hook that eventually gets bypassed. Wire this in Phase 0, before there is anything to catch.

When the guard fires, the fix is to remove the content and — if it was committed — rewrite history before pushing. Never suppress the guard to make CI pass.

### 12.6 Secret scanning and `.gitignore` discipline

This is a public repository and it will hold API keys during development. Phase 0 establishes:

- `.gitignore` covering `.env`, `.env.*` (except `.env.example`), `data/`, `*.db`, `*.onnx`, `models/`, `fixtures/media/`, and all build output.
- A secret-scan step that fails on anything resembling an API key, token, or credential (ADR-0012). CI runs a **version-pinned, checksum-verified gitleaks** binary. The pre-commit hook runs `tools/guard/secretscan.py`, a standard-library regex fallback covering the key shapes relevant here, so the hook works whether or not gitleaks is installed locally. `doctor` reports which is active. Defence in depth: the local check is fast and approximate, CI is thorough and authoritative, and GitHub push protection is the backstop if both are bypassed.
- **Hooks are activated via `core.hooksPath`.** They live in a tracked `.githooks/` directory and are wired up by `tools/doctor/` as a bootstrap step, because `.git/hooks/` is not tracked and a hook that does not activate on clone protects nothing. A fresh clone is unprotected until `doctor` runs once — which is why the guard runs in CI as well, and why `docs/SETUP.md` makes `doctor` step one.
- GitHub's own push-protection and secret-scanning enabled on the repository.
- `.env.example` documents every variable with a placeholder value and never a real one.

If a key is ever committed: **rotate it immediately**, then clean the history. Rotating first matters more than cleaning — assume anything pushed to a public repository is compromised the moment it lands.

---

## 13. Learning Requirements

The author is new to Rust and React and must be able to explain this project in an interview. These are hard deliverables.

### 13.1 `docs/HOW_IT_WORKS.md`

A plain-English explanation of the entire system, assuming no prior knowledge. Updated every phase. Structure: what the app does → what happens when you press play, traced end to end → each subsystem in a section of 300–600 words with an analogy and a diagram → where to look in the code. No jargon without a definition. If a section can't be explained without three other concepts, explain those first.

### 13.2 `docs/learning/phase-NN-notes.md`

Written at the end of every phase, **lean** (ADR-0016). Four sections:

1. **What we built** — 3–5 bullets.
2. **Why this approach** — 2–3 bullets, naming the alternatives rejected.
3. **New concepts** — a **list** of concept plus `file:line` pointer. No prose explanation. `Arc<Mutex<T>> — torrent/scheduler.rs:42` is the whole entry.
4. **Five self-check questions** — written now, **asked at the next tier boundary** (§10.10).

**The code tour section is dropped.** A tour traced from the real code on demand is better than one written from memory and immediately stale.

The principle: **record what cannot be reconstructed** — the decision, the gotcha, the pointer to where a concept lives. Explanatory prose can be regenerated from the code later, so it is not written now.

### 13.3 `docs/GLOSSARY.md`

Every domain term (piece, swarm, seeder, DHT, magnet, VAD, HNSW, ANN, BM25, nDCG, contextual bandit, embedding, collaborative filtering, muxing, hardware decode, ASS/SSA) and every stack term the author might be asked about. One clear paragraph each, with a link to where it's used in the codebase.

### 13.4 `docs/INTERVIEW_PREP.md`

Built up from Phase 8 onward. Likely interview questions about this project, with real answers grounded in the actual code:

- "Walk me through the architecture."
- "What was the hardest problem?"
- "How does the recommender avoid a filter bubble?"
- "Why Rust for the backend?"
- "How do you get a torrent to start playing in eight seconds?"
- "How do you know your subtitle alignment works?"
- "What would you do differently?"
- "What's the biggest weakness in this codebase?"

Answers must be honest, including about weaknesses. A candidate who can name their project's flaws is more convincing than one who can't.

---

## 14. Prerequisites and External Services

All free. Phase 0 verifies current terms for each and records them in `docs/SETUP.md` — terms change, so check rather than trusting this table.

**Development prerequisites** (checked by `tools/doctor/`): Rust stable with the MSVC toolchain, Node, MSVC C++ build tools, the Windows SDK, the WebView2 runtime, git, FFmpeg, and **Python 3.12+** (ADR-0012 — required by `tools/guard/` and `tools/doctor/`, which use the standard library only and need no `pip install`). Python is a *development* prerequisite; a user running a built application never needs it.

**No API key is required to run the application** (ADR-0013). The offline catalogue — IMDb datasets plus MovieLens, both free downloads with no account — supplies titles, years, runtimes, genres, cast, crew and ratings, and semantic search, the taste model, the recommender and the discovery engine all run on it unchanged. **Every service below is optional enrichment**, and none of their keys ever ship in the build.

| Service | Needed for | Cost | Notes |
|---|---|---|---|
| **TMDB** | Artwork, rich detail, cast headshots | **The user's own free key**, instant, non-commercial | Register at themoviedb.org → Settings → API. **Optional** — offered in onboarding as ~30 seconds of work, with a "later" that is not a dead end (ADR-0013). **No key ever ships with the application** (ADR-0027): each user supplies their own, per profile, in settings, under their own acceptance of TMDB's terms, and may remove it at any time. Every TMDB-dependent surface degrades to the §9.4 typographic treatment rather than breaking. |
| **AniList** | Anime metadata, relations, **per-entry** episode numbering and airing schedules | Free, public GraphQL, no key | Required for anime. **Publishes no absolute episode number** (ADR-0031) — an entry is one cour, so its numbering restarts each season. **Its list is never copied** (its terms; ADR-0072): it is asked about the shows a person opened or follows, and Wikidata says what is anime. |
| **Wikidata** and **Wikipedia** | Countries and movements (ADR-0055), the cast's photos (ADR-0064), and everything there is to read: which works exist, which film was made from which, what each is about (ADR-0067) | Free, no key; Wikidata's facts are in the public domain, Wikipedia's words are named where they are shown | Asked on each PC, never shipped. |
| **Jikan** | MyAnimeList mirror, supplementary anime data | Free, no key, rate-limited | Optional fallback. |
| **IMDb datasets** | Offline title/rating/crew index | Free download, no account | `datasets.imdbws.com`. Non-commercial use. |
| **MovieLens** | Item-item collaborative filtering signal | Free download, no account | GroupLens; use the largest set the machine can ingest. |
| **OpenSubtitles.com** | Hash-matched subtitles | Free account, **heavily rate-limited** (single-digit downloads/day on the free tier) | **Design around this.** See below. |
| **Fanart.tv** | High-quality logos, backgrounds, clearart | Free personal key | Optional; noticeably improves the UI. |
| **Trakt** | Watch history sync, scrobbling | Free API key | Phase 20. |
| **Debrid** | Optional fast direct streaming | ~€3–4/month | Explicitly optional. Never required. |

**Important consequence of the OpenSubtitles rate limit:** the free tier is too small to be the primary subtitle source. The pipeline in Phase 10 must therefore prioritise, in order:

1. **Subtitle tracks embedded in the media file itself** — MKV releases usually carry them, they are by definition perfectly synced, and they cost nothing. *This should be the default path and will handle the majority of cases.*
2. Subtitles present as sidecar files alongside the media (local library, or in the torrent's file list).
3. OpenSubtitles hash match — spend the daily quota only where the first two failed.
4. Other free providers (Podnapisi and similar public APIs), then alignment.
5. Tier 2 only: locally generated via Whisper.

Treat the quota as a scarce resource with a budget and a cache. This constraint produces a better design than an unlimited API would have.

---

## 15. The Phases

29 phases, `0`–`28`. Each is scoped to one Claude Code session where possible; larger ones state their expected session count.

**Every phase, 0–28, is finished at full depth** (ADR-0043): no tier is cut, and Tiers C and D get the same rigour as Tier B, within about two weeks of 2026-11-06. The tiers in Appendix E remain checkpoints for the understanding gate, not stopping points.

**Session counts are historical estimates, not a plan** (ADR-0040). From Phase 7 the phases run back to back at the author's pace: as fast as the work can be done *and verified*. Speed comes from not waiting and from scoping each phase to its exit criteria — never from skipping a check, marking a criterion met without evidence, or carrying one that could be met now.

**Phase 8 is the first demoable milestone** — a working vertical slice — and it exists that early on purpose.

Each phase spec below is copied into `docs/phases/phase-NN-<slug>.md` at the start of the phase and gains a retrospective at the end.

**Each phase also builds the Appendix F improvements assigned to it** (ADR-0046): deliverables, not exit criteria, each done or carried by name when the phase closes.

---

### Phase 0 — Bootstrap and Project Infrastructure
**Depends on:** nothing. **Sessions:** 1.

**Goal.** Create a repository that already looks like a serious project before it does anything.

**Deliverables.** Git repo initialised and pushed. Full directory skeleton from Section 7. `LICENSE` (GPL-3.0), `README.md` (skeleton with the pitch section drafted), `CONTRIBUTING.md`, `CHANGELOG.md`. `PROJECT_STATE.json` with all 29 phases enumerated and their exit criteria populated from this document, plus its JSON schema. `PROGRESS.md`, `SESSION_LOG.md` with entry one. `docs/SETUP.md` listing every prerequisite with verified current terms and step-by-step key acquisition. `docs/GLOSSARY.md` seeded with 30 terms. `docs/HOW_IT_WORKS.md` skeleton. ADRs 0001–0008 recording the decisions already locked in Section 5. `.github/` with CI workflow (initially: fmt, clippy, test on a hello-world), issue templates, PR template. `.gitignore` per §12.6. `.env.example`. Conventional-commit enforcement via a commit-msg hook.

**Also, and importantly — the safety rails:**
- `tools/guard/` — the posture guard (§12.5), wired into CI and a pre-commit hook, with its denylist. Build this *before* there is anything to catch.
- Secret scanning in CI and pre-commit (§12.6); GitHub push protection and secret scanning enabled on the repo.
- `tools/doctor/` — a `doctor` script that checks every prerequisite (Rust toolchain and version, Node, MSVC build tools, Windows SDK, WebView2 runtime, git, FFmpeg, required env vars) and prints exactly what is missing and how to install it. Run it at the top of every session's start ritual. This turns "the build mysteriously fails" into "you're missing the C++ build tools, here's the link".
- `docs/RISKS.md` — the risk register from Appendix D, with owner, likelihood, impact, mitigation, and trigger for each. Reviewed at the start of every phase whose risks it names.
- `docs/DECISIONS_PENDING.md` — a running list of things deliberately deferred, so "we'll decide later" never becomes "we forgot".

**Exit criteria.**
- [ ] `git clone` on a clean machine + following `docs/SETUP.md` produces a working dev environment.
- [ ] CI passes on `phase/00-bootstrap`, and again on `main` after the merge. (§10.5 puts all phase work on a branch, so "green on `main`" can only be verified post-merge; both are required.)
- [ ] `PROJECT_STATE.json` validates against its schema and enumerates all 29 phases with their exit criteria.
- [ ] Eight seed ADRs exist and are non-trivial.
- [ ] **The posture guard fails CI when fed a deliberately-planted test string, and passes on the clean tree.** Verify it actually works — an unverified guard is worse than none, because it produces false confidence.
- [ ] Secret scanning fails CI on a deliberately-planted fake key.
- [ ] `doctor` correctly reports a missing prerequisite when one is removed from PATH.
- [ ] `docs/RISKS.md` exists with all Appendix D risks and at least one concrete trigger condition each.

**Learning note.** What each file in the repo root is for; what conventional commits and ADRs are and why professionals use them; how CI works.

---

### Phase 1 — Application Shell and Capability Tiers
**Depends on:** 0. **Sessions:** 1–2.

**Goal.** A Tauri app that opens, has the five-tab navigation, detects hardware, and has a clean typed IPC boundary.

**Deliverables.** Tauri v2 + React + TypeScript (strict) + Vite + Tailwind wired and building. Window: custom title bar, remembered size/position, minimum 1024×640. Left navigation rail with the five destinations (all placeholder screens) and collapse/expand. Typed IPC layer — Rust command definitions with a codegen or `specta`-style step producing TypeScript types, so the boundary can never drift. `tiers.rs`: detect RAM, physical cores, GPU and hardware-decode capability; classify into Tier 0/1/2; persist with manual override. A Settings screen showing detected hardware and which features the tier enables, in plain language. Structured logging (`tracing`) to a rotating file in `data/logs/`. Global error boundary and a Rust panic handler that writes a crash report locally.

**Technical de-risking spikes — do these BEFORE the rest of the phase.** Three decisions in Section 5 are bets, and each is depended on by a much later phase. Discovering in Phase 8 that libmpv cannot be embedded would be catastrophic; discovering it now costs a day. Each spike is throwaway code in `spikes/`, timeboxed to roughly two hours, with the finding written into `docs/RISKS.md` and an ADR if the answer changes a locked decision.

- **Spike A — libmpv in a Tauri v2 window** (risk R1). Prove a video can render, controlled from Rust, with UI drawn over it. Try the render-API-into-a-texture approach and the child-window-overlay approach. Note which works and what it costs.
- **Spike B — librqbit sequential streaming** (risk R2). Against a legal, well-seeded torrent (a Linux ISO or an Internet Archive item), measure time-to-first-usable-bytes with sequential priority, and confirm the API exposes enough control to build the Phase 7 scheduler.
- **Spike C — ONNX Runtime in Rust on Windows** (risk R3). Get `ort` building and running a quantised sentence-transformer, and measure latency and memory. **Measure query-embedding latency specifically** — model already loaded, a single ~30-token query, wall clock to a returned vector, p50 and p95, on the dev machine and on a constrained VM approximating Tier 0 — not just document-embedding throughput. Confirm the build does not require an unreasonable toolchain. **A p95 above ~30 ms escalates under §10.9**; do not widen the §2.3 80 ms search budget to accommodate it (ADR-0015). Because ONNX Runtime is now required on all tiers, this spike gates Phase 5 — run it early in the phase, not last.

**If a spike fails, stop and escalate under §10.9.** The fallback for each is recorded in Appendix D. Do not proceed to the rest of Phase 1 hoping it will work out later.

**Exit criteria.**
- [ ] All three spikes completed, with findings and measurements recorded in `docs/RISKS.md`.
- [ ] Any spike that failed has an ADR recording the fallback decision and the author's approval.
- [ ] App launches to interactive in < 2 s on the dev machine (**Tier 2 target**; the governing budget is §2.3's < 4 s on Tier 0).
- [ ] IPC types are generated, not hand-written; changing a Rust command signature breaks the TypeScript build.
- [ ] Tier detection is correct on the dev machine and on a deliberately-constrained run (simulate Tier 0 via override).
- [ ] Idle RAM < 200 MB on the dev machine (**Tier 2 target**; the governing budget is §2.3's < 250 MB on Tier 0).
- [ ] A deliberately-triggered panic writes a crash log and shows a graceful error screen.

**Learning note.** What Tauri actually is (webview + Rust process, not a browser); how IPC works and why the type generation matters; Rust's `Result` and error handling; what React strict mode does.

---

### Phase 2 — Design System and Visual Language
**Depends on:** 1. **Sessions:** 1–2.

**Goal.** The complete visual language, built and documented, before any product UI exists.

**Deliverables.** All Section 9 tokens as CSS custom properties, consumed by a Tailwind theme extension. Fonts bundled locally. A component gallery route (`/design`, dev-only) rendering every primitive in every state. Primitives: `Button` (primary/secondary/ghost/danger × sizes × loading/disabled), `IconButton`, `Input`, `Select`, `Toggle`, `Slider`, `Tabs`, `Tooltip`, `Popover`, `Dialog`, `Toast`, `Skeleton`, `Spinner`, `Badge`, `ProgressBar`, `Rating`. Media primitives: `PosterCard`, `EpisodeCard`, `ChannelCard`, `Rail` (virtualised, momentum scroll, edge-bleed, keyboard-navigable), `HeroBanner`, `EmptyState`. A focus-management system with visible rings and correct tab order. Full keyboard navigation infrastructure including a `Ctrl+K` command palette shell. `prefers-reduced-motion` support throughout. A contrast audit script that fails CI if any token pair used for text drops below AA.

**Exit criteria.**
- [ ] Every primitive renders correctly in the gallery, in all states.
- [ ] The entire gallery is navigable by keyboard alone with visible focus at every step.
- [ ] Contrast audit passes.
- [ ] A rail of 500 poster cards scrolls at 60 fps with no dropped frames.
- [ ] `docs/specs/design-system.md` documents every token and component with usage rules.

**Learning note.** Why a design system before features; what design tokens are; how CSS custom properties enable theming; virtualisation and why rendering 500 DOM nodes is a mistake.

---

### Phase 3 — Data Layer and Portable Storage
**Depends on:** 1. **Sessions:** 1–2.

**Goal.** The database schema everything else depends on, designed once, correctly.

**Deliverables.** SQLite via `sqlx` with WAL mode, in portable `./data/` by default with an installed-mode option. A migration system with forward and backward migrations, tested. Core schema: `media_items` (the generic type from §6.2), `external_ids`, `titles` (multi-language, romaji/native/english variants), `people`, `credits`, `genres`, `keywords`, `series`, `seasons`, `episodes` (with both seasonal and absolute numbering columns and a reconciliation table), `collections`, `profiles`, `watch_events`, `playback_positions`, `watchlist_items`, `local_files`, `local_file_matches`, `sources_config`, `settings`. Repository-pattern access layer — no raw SQL outside `persistence/`. A generic `media_kind` discriminator with `film | episode | series | anime_film | anime_series | live_channel | manga_chapter | comic_issue` so Phases 25–26 need no migration. Backup-on-migrate, and an export/import of the whole profile as a portable archive.

**Exit criteria.**
- [ ] All migrations run forward and backward cleanly against a populated database.
- [ ] Schema documented with an entity-relationship diagram in `docs/ARCHITECTURE.md`.
- [ ] A database populated with 500,000 synthetic media items answers **indexed lookups in under 100 ms**. (The 100 ms budget is the lookup alone; bulk insertion of the 500,000 rows has no time budget and is measured and recorded separately in `docs/PERFORMANCE.md`.)
- [ ] Copying the app folder to another location and launching it preserves all data.
- [ ] An ADR records why the schema is generic over media kind.

**Learning note.** Relational schema design; why `sqlx`'s compile-time checking matters; what WAL mode is; migrations; the repository pattern; why designing for manga now costs nothing and retrofitting later costs weeks.

---

### Phase 4 — Metadata Backbone
**Depends on:** 3. **Sessions:** 2–3.

**Goal.** A local catalogue of hundreds of thousands of titles that works offline, enriched live on demand.

**Deliverables.** `tools/ingest/`: a pipeline that downloads IMDb datasets, normalises them, joins TMDB data, marks what is anime from Wikidata's list (ADR-0072), and populates the database. Resumable — it must survive interruption. Progress reporting. A first-run flow that either ships a prebuilt index or builds it in the background with a good progress UI (the app is usable during the build, searching what's ingested so far). Live API clients for TMDB, AniList, Jikan, Fanart.tv with: a shared rate limiter, exponential backoff, a persistent response cache with sensible TTLs per resource type, and graceful offline behaviour. Image handling: lazy fetch, disk cache with a size budget, WebP re-encoding, blurhash placeholders. External-ID cross-mapping (TMDB ↔ IMDb ↔ AniList ↔ MAL) with conflict resolution rules.

**Exit criteria.**
- [ ] Full ingestion completes on the dev machine and the resulting database is under a documented size budget.
- [ ] Ingestion killed mid-run resumes correctly.
- [ ] Catalogue lookups work with the network disconnected.
- [ ] Rate limits are never exceeded under a stress test of 1,000 rapid lookups.
- [ ] Anime titles resolve across AniList and TMDB with correct ID mapping for a hand-checked set of 50 titles including tricky cases (long-running shonen, split-cour seasons, films tied to series).
- [ ] **The catalogue is fully usable with no TMDB key** (ADR-0013): titles, years, runtimes, genres, cast, crew and ratings all present from IMDb + MovieLens alone. TMDB enrichment adds artwork and rich detail and is verified to be additive, never load-bearing.
- [ ] **The embedding artefact is produced and published** (ADR-0014) by a reproducible script in `tools/ingest/`, run on the author's machine. It is deterministic, checksummed, resumable, and records model identity, quantisation, embedding dimension, document-builder version and catalogue snapshot date. The application refuses to load an artefact whose model identity does not match its own, and degrades to FTS5-only search when the artefact is absent.

**Catalogue freshness** (ADR-0030, `docs/specs/catalogue-freshness.md`). The datasets are a snapshot and IMDb republishes daily, so the catalogue is stale the moment it is built. **Incremental refresh**: re-download, scan, and insert only titles whose numeric id is above the highest already held. **IMDb's files sort as TEXT, not as numbers** (ADR-0032) — `"tt10001008" < "tt1000101"` — so a newly issued id lands mid-file and there is no position to seek to. The saving is real regardless: the expensive half is the 2.7-million-row insert, not the read. Measured at **71 s** against 219 s for a full re-ingest. `title.episode` refreshes daily on its own. **AniList airing schedules**, which are public and need no key, give exact air times for anime, asked for over all the seasons of the shows a person opened or follows (ADR-0072).

**Learning note.** ETL pipelines; why offline-first beats API-first here; rate limiting and backoff; caching strategy and TTL choice; the anime metadata problem specifically.

---

### Phase 5 — Semantic Search Engine
**Depends on:** 4. **Sessions:** 2.

**Goal.** Search that understands meaning, is instant, works offline, and never gets an exact title wrong.

**Deliverables.** FTS5 index over titles, alternative titles, people, and keywords, with BM25 ranking and trigram fuzzy matching for typos. `ort` (ONNX Runtime) running a quantised sentence-transformer; a document text builder that composes each item's embedding input from synopsis, genres, keywords, director, mood descriptors, and era. HNSW index over the embeddings, persisted to disk, memory-mapped. **Reciprocal rank fusion** combining BM25 and vector results, with an exact-title short-circuit that guarantees a literal title match always ranks first. Query understanding: detect and extract structured filters from natural language (year ranges, "in Japanese", "under 100 minutes", "directed by") and apply them as constraints rather than as embedding input. Tier 0 path: **catalogue document** embeddings precomputed and downloaded, never generated on device — but the user's query *is* embedded on device on every tier, since that is one forward pass over ~30 tokens (§8, ADR-0015). The 80 ms p95 budget below includes it. Search UI: instant results as you type, grouped by kind, with keyboard navigation and a "why this matched" hint on semantic results. `fixtures/search/` corpus and the relevance eval harness. **A person's name** (ADR-0057, the author: "i searched zendaya and it did not display a single movie of hers"): a query that is exactly a credited person's name, case and accents aside, shows their films and shows best known first, each saying why ("With Zendaya", "Directed by …"), never single episodes, after exact titles and before other matches.

**Exit criteria.**
- [ ] p95 keystroke-to-results < 80 ms over the full catalogue.
- [ ] Exact-title top-1 rate is 100% on the fixture corpus.
- [ ] nDCG@10 > 0.75 on the semantic query set.
- [ ] "films about grief that aren't depressing" and "like Wong Kar-wai but Korean" both return defensible results — documented with screenshots in the case study.
- [ ] Works fully offline.

**Learning note.** What an embedding is, geometrically; BM25 in one paragraph; why hybrid search beats either alone; approximate nearest neighbour and the HNSW trade-off; reciprocal rank fusion; nDCG.

---

### Phase 6 — Source Resolver and Addon Protocol
**Depends on:** 3. **Sessions:** 1–2.

**Goal.** The interface every source in the system will implement, forever. Get this right.

**Deliverables.** The `SourceBackend` trait (§6.1) and its types: `MediaQuery`, `SourceCandidate` (with quality, language, codec, size, health, provenance), `PlayableStream`, `BackendCapabilities`. A resolver that queries backends concurrently with per-backend timeouts, deduplicates, and merges results. Backend registry with enable/disable, ordering, and per-backend health tracking. **The addon manifest format**: a declarative TOML/JSON schema describing a source, published as `crates/source-protocol` with a JSON Schema and a specification document in `docs/specs/addon-protocol.md`. Three reference backends: `LocalFileBackend` (stub until Phase 12), `InternetArchiveBackend` (real, working, legal), `DirectHttpBackend` (user-supplied URLs). An addon installation UI: paste a manifest URL, see what it declares, confirm, enable — with plain-language explanations and no raw JSON in the primary path. A catalogue browser that fetches a user-supplied catalogue URL; **no default URL ships**.

**Search-triggered catalogue backfill** (ADR-0030). When a search misses and the resolver finds a candidate anyway, create the catalogue entry from what the resolver learned — Phase 12's filename parser already yields a title, a year and often a season and episode, which is enough for a minimal row. This is what stops an out-of-date catalogue being a dead end: a miss becomes self-healing rather than permanent. Backfilled rows are **marked as such**, so a later bulk refresh reconciles rather than duplicating, and a row that later matches a real IMDb id is merged. It runs after results are shown and must never block a search.

**Exit criteria.**
- [ ] Adding a new backend requires implementing one trait and registering it — no changes elsewhere.
- [ ] The Internet Archive backend returns real, playable results.
- [ ] A malformed or hostile addon manifest is rejected with a clear error and cannot crash or hang the app.
- [ ] Backend timeout: one slow backend never delays results from the others.
- [ ] `docs/specs/addon-protocol.md` is complete enough that a third party could implement a backend from it alone.
- [ ] Repository-wide grep confirms zero indexer names or URLs anywhere, including tests and docs.

**Learning note.** Trait objects and `async_trait` in Rust; designing an interface you can't change later; concurrent queries with timeouts; why declarative-over-executable matters for untrusted input.

---

### Phase 7 — Torrent Engine and Streaming Server
**Depends on:** 6. **Sessions:** 2–3.

**Goal.** Torrents that stream, not torrents that download. This is the hardest engineering in the project.

**Deliverables.** `librqbit` integrated in-process. Magnet and `.torrent` parsing, DHT, peer discovery, trackers. **The streaming scheduler** — the heart of it: a deadline-driven piece prioritisation window that keeps the pieces just ahead of the playhead at highest priority, maintains a rarest-first background fetch for the rest, and re-prioritises within 2 s when the user seeks to an unbuffered region. A local HTTP server exposing an in-progress torrent as a seekable stream with correct HTTP range support, so libmpv can treat it as an ordinary file. File selection within multi-file torrents (pick the episode, ignore the sample and the readme). Swarm health probing: measure achievable throughput on the first pieces and expose it. Bandwidth limits, connection limits, and seeding policy, all user-configurable with sane defaults — **seeding stops at completion by default**, because seeding is uploading and uploading is distribution, and that is the side enforcement actually targets. **Network interface binding**: the engine binds to a chosen adapter so that if a VPN drops, torrent traffic stops rather than silently falling back to the real connection. This is the single highest-value user-safety feature in the phase and qBittorrent has it for the same reason. Session persistence across restarts. Per-torrent state and progress events streamed to the frontend. **Disk** (ADR-0057, the author's answers after 524 GB of streams were found kept): streaming fetches only the file being watched, never the rest of a pack; streamed torrents are a cache of at most 20 GB (a setting), the least recently watched deleted first, never what is playing and never a download.

**Exit criteria.**
- [ ] Playback begins in < 8 s on a healthy swarm (measured against a legal, well-seeded Internet Archive or Linux ISO torrent).
- [ ] Seeking to an unbuffered region resumes playback in < 5 s.
- [ ] Sequential mode never starves — the buffer ahead of the playhead is maintained under a documented bandwidth floor.
- [ ] Correct behaviour on a dead swarm: clear, fast failure, not an indefinite hang.
- [ ] Range requests are byte-correct — verified by streaming a file and comparing its hash to a full download.
- [ ] **Measured against qBittorrent on both axes** and both numbers published: time-to-first-frame on a healthy swarm, and sustained bulk throughput on the same torrent. Losing on bulk is a finding, not a failure — ADR-0029 exists so the project does not have to win that comparison — but the comparison must be made rather than left implicit.
- [ ] Binding to a specific network interface works, verified by disabling that adapter mid-download and confirming traffic stops rather than falling back.
- [ ] `docs/specs/streaming-scheduler.md` explains the algorithm with a diagram.

**Learning note.** How BitTorrent works — pieces, swarms, DHT, rarest-first; why sequential download conflicts with swarm health and how the scheduler balances them; HTTP range requests; async Rust and `tokio`; backpressure.

---

### Phase 8 — Player Core — **MILESTONE: FIRST DEMOABLE BUILD**
**Depends on:** 5, 7. **Sessions:** 2–3.

**Goal.** Search for something, press play, watch it. The vertical slice that proves the whole thing works.

**Deliverables.** libmpv embedded and rendering into the Tauri window, with hardware decoding enabled and a software fallback path. A custom player UI drawn over it — not mpv's OSD: play/pause, a scrub bar with buffered-range and torrent-download indication, volume, time, fullscreen, audio-track and subtitle-track selectors, playback speed. Full keyboard control (space, arrows, `J`/`K`/`L`, `F`, `M`, `,`/`.` frame step, `[`/`]` speed). **Xbox controller control** (ADR-0041): a gamepad layer over the Gamepad API that drives focus navigation on every existing screen and the player's controls, with the ten-foot focus treatment. Chrome auto-hide. Position saving on exit and resume on reopen. A minimal detail page: poster, synopsis, cast, and a play button that goes through the resolver. Wire search → detail → resolve → play end to end.

**Exit criteria.**
- [ ] A user can search, click, and watch — from a local file, from the Internet Archive backend, and from a configured P2P source.
- [ ] Playback of 4K HEVC HDR uses hardware decode (verified in logs and by CPU usage).
- [ ] Seeking is frame-accurate and responsive.
- [ ] Position resume works across app restarts.
- [ ] With only an Xbox controller, a user can browse to a film, start it, pause, seek and leave the player — tested with a simulated gamepad in CI and confirmed once by the author with a real controller.
- [ ] **A demo GIF of this flow exists and is in the README.**
- [ ] Tag `phase-08`, and celebrate — this is the first thing worth showing anyone.

**Learning note.** How video playback actually works — container, streams, codecs, decode, present; what hardware decode does; why embedding a player beats building one; the mpv property/command API.

---

### Phase 9 — Intelligent Source Selection
**Depends on:** 8. **Sessions:** 1–2.

**Goal.** The user picks a language and a quality. The app does everything else, invisibly and well.

**Deliverables.** A scoring function over `SourceCandidate`s combining: swarm health (seeders, peers, measured throughput), size-versus-quality plausibility (catching fakes and mislabels), release-group and encoding reputation heuristics, codec and HDR compatibility with the user's hardware, audio-track languages present, subtitle presence, and local availability (a local file always wins). Fake and mislabel detection: a 700 MB "4K" file is a lie; a 60-minute file for a 140-minute film is a lie. Language selection as a **first-class UI concept** — a Netflix-style language dropdown listing available audio languages, which resolves to whichever candidate actually carries that audio track, with dub/sub distinction for anime. Quality selection the same way, defaulting to the best the hardware and connection support. Automatic fallback: if the top candidate fails to start within a timeout, silently try the next, and log why. **The TV focus language** (ADR-0042), built here because every later screen inherits it and this phase's language and quality pickers are its first users: the white ring with its halo, grow, lift, stick tilt, sheen, press, the gliding ring, TV mode's 125% scale and safe margin, the button-hints footer, navigation sounds, rumble, and View for full screen, all in `src/design-system/focus/`. The hidden expert panel (`Ctrl+Shift+S` and a Settings toggle) showing the full ranked candidate list with every score component — this is both a debugging tool and a compelling demo. A "why this source" one-liner under the play button.

**Exit criteria.**
- [ ] Scoring is a pure function with unit and property tests over a fixture set of candidate lists.
- [ ] Selecting "Hindi" plays a source with a Hindi audio track, or clearly reports that none is available.
- [ ] Selecting 4K plays genuine 4K, or explains why it can't.
- [ ] A deliberately-failing top candidate falls back within 10 s with no user action.
- [ ] The expert panel's score breakdown is legible and matches the code.
- [ ] `docs/specs/source-scoring.md` documents every term in the scoring function and its weight, with justification.
- [ ] The TV focus language (ADR-0042) is in the design system, and `tools/uiaudit` proves it in TV mode: the white ring is visible on every focus stop, the ring glides rather than jumps, the 125% scale and safe margin hold at 1920×1080, and under reduced motion no transform remains.

**Learning note.** Designing a scoring function; why weights need justification and testing; the fake-detection heuristics; how to build an abstraction that hides complexity without hiding failure.

---

### Phase 10 — Subtitle Pipeline
**Depends on:** 8. **Sessions:** 2.

**Goal.** Subtitles are in sync on the first frame, always, with no user action. Ever.

**Deliverables.** The priority chain from Section 14: (1) embedded tracks in the media file — the default and most common path, always perfectly synced; (2) sidecar files found next to the media or inside the torrent; (3) OpenSubtitles hash match, quota-budgeted and cached; (4) other free providers; (5) alignment of whatever was found. **The aligner** (`crates/subtitle-align`, a standalone crate): extract a voice-activity signal from the audio track via FFmpeg + a VAD, build a comparable signal from the subtitle timings, and solve for offset *and* framerate scale by cross-correlation — handling the 23.976↔25 fps drift that a pure offset cannot. Confidence scoring; refuse to apply a low-confidence alignment and fall back rather than making things worse. A live `±` nudge in the player (`G`/`H` keys) that persists per file and per subtitle. Styling controls: font, size, position, background, and proper ASS/SSA rendering preserved when the source uses it. Language preference ordering per profile. `fixtures/subtitles/` corpus and the alignment eval harness. Tier 0: chain steps 1–3 plus the duration heuristic and the manual nudge; alignment is Tier 1+.

**Exit criteria.**
- [ ] > 90% of the fixture corpus aligns to within 150 ms.
- [ ] A 23.976 vs 25 fps mismatch is detected and corrected, not just offset.
- [ ] Embedded tracks are found and used without any network request.
- [ ] The OpenSubtitles daily quota is respected and never exceeded; quota state is visible in Settings.
- [ ] The manual nudge persists across sessions for the same file.
- [ ] `crates/subtitle-align` is independently testable and documented as a standalone crate.

**Learning note.** Voice activity detection; cross-correlation as a way to align two signals; why framerate scaling is a multiplication and offset is an addition, and why you need both; confidence thresholds and knowing when not to act.

---

### Phase 11 — Player Experience Layer
**Depends on:** 8, 9, 10. **Sessions:** 2.

**Goal.** The player becomes better than the commercial ones.

**Deliverables.** **Airing awareness** (ADR-0030): a series page must be able to show "S03E07 airs Thursday" **without an episode row existing**, because AniList knows an episode is scheduled before IMDb lists it. Next-episode UI reads from the schedule as well as the catalogue. **The pause overlay** — the signature feature. On pause, a Prime-X-Ray-inspired panel slides in **from the right** over a dimmed, blurred frame, the frame staying visible on the left and the D-pad moving into the panel (ADR-0043): full cast with headshots, director and key crew, ratings (IMDb, TMDB, and AniList for anime — **not** Rotten Tomatoes, which has no free API and whose scraping would violate its terms), runtime remaining, the current chapter, trivia and goofs, soundtrack, and "more like this". Clicking a cast member opens their filmography. It must be beautiful — this is the screenshot people will remember. (Face recognition arrives in Phase 23; until then it shows the full cast list, well-designed.) Next-episode handling with a countdown and a preview card. **When a film ends**, the credits play in full, then a calm end card: what you watched, rate it, what next (ADR-0043); a series keeps the countdown. **An in-app mini player**: keep watching in a corner while browsing, separate from Windows picture-in-picture (ADR-0043). **The TV keyboard** (ADR-0043): on every text field in the app, a Netflix-TV grid (a–z / 0–9 left, results live beside it) with title suggestions, recent searches and word completion from the catalogue; A types, B closes, X backspaces, Y types a space, LT/RT move the cursor, LB/RB switch letters and symbols, Menu submits; a voice key arrives with Phase 21. Episode navigation within the player. Chapter markers on the scrub bar. Thumbnail previews on scrub-bar hover, generated in the background via FFmpeg and cached. Picture-in-picture. Audio delay control. Video filter controls (brightness, contrast, saturation) for badly-encoded sources. Statistics-for-nerds overlay showing decode path, dropped frames, bitrate, and swarm state.

**Exit criteria.**
- [ ] The pause overlay is visually excellent and appears in < 200 ms.
- [ ] Scrub thumbnails generate without stuttering playback.
- [ ] Next-episode autoplay works and is disableable.
- [ ] All player features are keyboard-accessible and documented in a shortcuts overlay (`?`).
- [ ] Manual test plan for playback passes on all three tiers.
- [ ] With only a controller, every text field in the app can be filled from the on-screen keyboard, and its suggestions, recent searches and word completion work (ADR-0043).

**Learning note.** Why the overlay data is available but scene-level data isn't; background work without blocking playback; how thumbnail sprites work.

---

### Phase 12 — Local Library Engine
**Depends on:** 4. **Sessions:** 2–3.

**Goal.** Point it at a folder. It figures out what everything is, correctly.

**Deliverables.** Folder registration with recursive scanning and live filesystem monitoring (`ReadDirectoryChangesW` via `notify`), handling moves, renames, and deletions without a rescan. `crates/filename-parser`: a standalone, well-tested parser extracting title, year, season, episode, absolute episode number, resolution, source (BluRay/WEB/etc.), codec, audio, language, and release group from real-world filenames — including scene releases, anime fansub conventions, and multi-episode files. **Multi-signal matching**: combine parsed filename data with actual file evidence — duration from FFprobe, resolution, audio track languages, embedded container title metadata, folder context, sibling files — and score candidates from the catalogue. A tunable confidence threshold. **The review queue**: only genuinely ambiguous items surface, presented as a side-by-side poster comparison resolved with one click, with the option to search manually. Decisions are remembered and used to improve future matching of similar names. Batch resolution for series where one decision settles many files. `fixtures/filenames/` corpus (500+ hand-labelled cases) and the identification eval harness.

**Exit criteria.**
- [ ] > 95% top-1 accuracy on the fixture corpus.
- [ ] < 1% false-confident rate — being wrong while confident is the worst failure mode here.
- [ ] Scanning 10,000 files completes in under 3 minutes and does not block the UI.
- [ ] Renaming a file outside the app is detected and does not create a duplicate.
- [ ] The review queue is genuinely pleasant to use — resolving 20 ambiguous items takes under a minute.
- [ ] `crates/filename-parser` is documented and independently useful.

**Learning note.** Parsing messy real-world input; why multiple weak signals beat one strong one; confidence thresholds and the asymmetry between being wrong and being unsure; filesystem watching on Windows.

---

### Phase 13 — Download Manager and the Stream-vs-Download Advisor
**Depends on:** 7, 9, 12. **Sessions:** 1–2.

**Goal.** Downloading is first-class, and the app tells you honestly which is the better choice.

**Deliverables.** A download manager: queue with priorities, pause/resume/cancel, per-download and global bandwidth limits, scheduling (start after midnight), completion notifications, and automatic filing into the local library so a completed download is indistinguishable from a file you already had. **A Downloads page** — its own surface, reached from the masthead's Downloads button, which shows live progress and the count of active items (ADR-0037), showing the queue, per-item progress, speed, seeds/peers, ETA and the reason each item was queued, with the same design language as every other screen. The manager without a surface was an inconsistency in this document: §7's feature list omitted it entirely. **A pluggable download backend** (ADR-0029): librqbit by default, and a user's own **qBittorrent over its Web API** when one is configured — detected, never bundled, never required, and falling back to librqbit if it is not running. The queue is backend-agnostic, so an item files into the library identically whichever moved the bytes. **qBittorrent is a transport only**: its search plugins, RSS feeds and tracker lists are never read, which would be a §2.1 violation arriving by the back door. **The advisor**, combining all four signals the author asked for: (1) measured swarm health versus the bitrate the file requires, producing a stall-probability estimate; (2) free disk space and existing local availability; (3) learned network conditions by time of day, suggesting overnight downloads for large files; (4) taste-model input — something predicted to be a favourite and a likely rewatch is worth the disk, something being sampled is not. Presented as a single clear recommendation with a one-line reason, not a wall of statistics, with the other option always one click away. Storage management: a library size budget, a "cleanup" view showing watched downloads by size and age, and per-item keep/delete decisions.

**Exit criteria.**
- [ ] The advisor's recommendation is correct (matches what actually happens) in at least 8 of 10 manual trials across varied swarm conditions.
- [ ] A download completed through the qBittorrent backend files into the library identically to one completed through librqbit, verified by comparing the resulting rows.
- [ ] With qBittorrent configured but not running, a queued download falls back to librqbit rather than failing.
- [ ] `tools/guard` rejects any code path that reads qBittorrent's search plugins, RSS feeds or tracker configuration.
- [ ] Downloads survive an app restart and resume.
- [ ] A completed download is automatically matched and appears in the local library with no user action.
- [ ] Bandwidth limits are actually respected, verified by measurement.
- [ ] The recommendation reason is a single readable sentence.

**Learning note.** Estimating whether a stream will stall; bitrate versus throughput; why the taste model belongs in this decision.

---

### Phase 14 — Profiles and First-Run Onboarding
**Depends on:** 3, 5. **Sessions:** 2.

**Goal.** A three-screen setup that a non-technical person completes in under two minutes, and that gives the recommender everything it needs.

**Deliverables.** Profile system: creation, avatar, optional PIN, Netflix-style picker on launch **only when there are two or more profiles** (otherwise straight to Home, ADR-0043), fast switching. Full isolation of taste model, history, watchlist, continue-watching, and playback preferences; shared downloaded files and metadata cache. A kids profile with content-rating limits. **The onboarding wizard**, three steps: (1) create profile; (2) taste — **defaulting to the three methods that need no artwork** (ADR-0013), since the app is fully functional with no TMDB key and a poster grid needs posters: import from Letterboxd CSV, Trakt, IMDb ratings export, or MAL/AniList XML; taste statements about pace, ambiguity, era, subtitles, runtime, and formal experimentation — *not* genre checkboxes; and a free-text "describe what you love" box embedded directly into the taste vector. The **adaptive poster grid** (3–4 rounds, each adapted to previous picks, choices spread to maximise information gain) appears as an additional round **only once artwork is available**. Where artwork is absent the equivalent surface is a **typographic title-card grid** — title, year, director, set in the §9.2 display serif — which for a cinephile app is arguably the better design anyway: it selects on knowledge and taste rather than poster recognition. Offering the optional ~30-second TMDB step sits here, framed as *unlock artwork and rich detail*, with a "later" that is not a dead end; (3) sources — optional, one paste-a-URL field with plain-language help and a "later" option that is not a dead end. **The app must be fully usable if step 3 is skipped**, via local files and the Internet Archive backend. Add-a-local-folder is offered inline in step 3 as the zero-configuration path.

**Exit criteria.**
- [ ] A first-time user with no technical knowledge reaches a populated Home screen in under two minutes. Test this on an actual person.
- [ ] A Letterboxd export of 500+ films imports correctly and is reflected in the taste model.
- [ ] Skipping the sources step leaves a functional, non-empty app.
- [ ] **Completing onboarding with no TMDB key produces a working, populated, good-looking app** (ADR-0013). Every artwork-bearing surface has a designed artwork-free state — a typographic fallback, never a grey rectangle.
- [ ] Profile switching is instant and leaks no state between profiles.
- [ ] Every onboarding screen is beautiful — this is the first impression.

**Learning note.** Cold-start in recommender systems; why an import beats a questionnaire; information gain in adaptive questioning; why taste statements beat genre checkboxes.

---

### Phase 15 — Taste Model
**Depends on:** 5, 14. **Sessions:** 2.

**Goal.** A rich, honest representation of what a person likes, built from what they actually do.

**Deliverables.** Signal collection with weights: completed (strong positive), abandoned early (strong negative, with the abandon point recorded), rewatched (very strong), watchlisted, explicitly rated, searched for, viewed detail page without playing (weak negative), time-of-day and session-length context. **Multi-vector taste representation** — not one average vector, because a person who loves both Tarkovsky and slasher films is not well described by their midpoint. Cluster the user's positive signals into taste *modes* (typically 3–8), each with its own vector, weight, and recency. Explicit axis extraction alongside the vectors: preferred eras, runtimes, countries, languages, subtitle tolerance, pacing, directors, and — importantly — *negative* preferences learned from abandons. Temporal decay so the model tracks a changing person, with a longer half-life for strongly-held preferences. A **taste profile screen** where the user can see their own model in plain language ("You gravitate toward slow, formally rigorous films from East Asia, and separately toward 1980s American genre cinema") and correct it — this is both a trust feature and a great demo.

**Exit criteria.**
- [ ] The model produces distinct, recognisable clusters for a synthetic profile with two deliberately unrelated tastes.
- [ ] Abandonment is weighted correctly — abandoning at 5 minutes and at 80 minutes mean different things.
- [ ] The taste profile screen describes a test profile in a way the author agrees is accurate.
- [ ] Temporal decay is tested with a synthetic profile whose taste shifts over simulated time.
- [ ] The model updates within 2 s of a watch event, without blocking the UI.

**Learning note.** User modelling; why a single average vector fails; clustering; implicit versus explicit signals; temporal decay and half-lives; the value of letting a user see and edit their own model.

---

### Phase 16 — Ready to Watch
**Depends on:** 15. **Sessions:** 3–4.

**Goal.** A person can install the app, set it up once, and watch anything they choose (from their own library, a stream, or a download) in a player and an interface that feel finished. This phase exists because the author used the release build after Phase 15 and found it was not usable yet, though every test passed (ADR-0045). It is judged by using the app, not only by fixtures.

**Deliverables.** **The hybrid player** (ADR-0045): clean while watching, like Netflix or Apple TV; a full panel one button away with VLC's depth: subtitles, subtitle style, subtitle sync, audio, speed, picture (aspect, zoom, brightness). Controls answer in under 100 ms. Opening, closing, the bar and the panels move without jumps or flicker. **Subtitles in the player**: a style editor (size, font, colour, outline, background box, position) previewed live over the picture and kept per profile; find and download from OpenSubtitles without leaving playback (the profile's own key); sync in 0.1 s steps with "align again"; load a file from disk. **The controller in the player** (TV-standard): A play/pause; left/right seek 10 s, hold to scrub; up/down volume; LB/RB previous/next episode or chapter; Y a subtitles quick menu; X an audio quick menu; Menu the full panel; B back. **The right stick scrolls everything**: the page or panel under focus, a long rail, the paused film's details, at a speed set by how far it is pushed, with focus following what scrolls into view. **TV shows from folders**: `Show (Year)/Season N/episodes`, `Show (Year)/` with flat `S01E03` files, anime absolute numbering mapped per season where the data allows (never cumulated, ADR-0031), and one show split across folders or drives merged into one; the folder names the show, so no episode is ever filed as a film. **The catalogue keeps itself current** (ADR-0030 made automatic): once a day, in the background and while idle, new titles and episodes from IMDb's updated files; AniList airing schedules every few hours; TMDB now-playing and airing for a profile with a key; Settings says when it last ran. **Home, in this order**: Continue watching; New episodes of your shows; Your library (shown the moment a scan finishes); New releases, filtered by taste; then the taste rails. **A first run that leaves the viewer ready to watch**: library folders (the scan starts at once); add-ons by address, checked live (does it answer, what does it offer); the app suggests none (§2.1); optional TMDB and OpenSubtitles keys, each with a link to get one and a live test; where downloads go (built-in engine or the user's own qBittorrent) with the VPN check. When no stream source is configured, the app says so plainly wherever play or download would be. **`SETUP.md`**: every prerequisite with its official download link and how to add it to the app (WebView2, FFmpeg, the model files, the IMDb and MovieLens datasets, the keys, an optional qBittorrent, an optional VPN) and how to add any add-on by its address. It names no content source. **Polish**: Settings section headings made clear and larger in the display face; the taste screen with its example films as cards, a clearer hierarchy, a live preview of Home after a correction, fewer words; first run and Home audited for layout, clipping, focus jumps and content flashing, at three window sizes.

**Exit criteria.**
- [ ] The player is hybrid as specified, every panel option is reachable by pad, controls respond in under 100 ms of input, and opening and closing show no flicker, all measured in the UI audit.
- [ ] Subtitles: the style editor applies live and persists per profile; find and download, sync in 0.1 s steps, and load from disk each work in the player, by pad.
- [ ] The controller works in the player as specified, and the right stick scrolls pages, rails, panels and the paused details, each covered by the pad-flow audit.
- [ ] A TV-layout corpus (season folders, flat, anime absolute, split across drives, including a real-world case like the author's) is identified with at least 98% of episodes right and no episode filed as a film.
- [ ] The catalogue refreshes daily in the background: titles and episodes released since the last refresh appear without the user doing anything, and a run on the real data adds the recent releases it lacked.
- [ ] Home's rails are in the specified order, and a finished library scan appears on Home within 2 s.
- [ ] A first run done only by pad leaves library folders, an add-on the user chose, keys and a download backend configured and tested; with no source, the app says so wherever play or download would be.
- [ ] `SETUP.md` lists every prerequisite with its official link and how to add it, and passes the posture guard.
- [ ] The author signs off a screenshot set of the player, first run, Home, Settings and the taste screen, and confirms a download and a stream work with a source of their choosing.

**Learning note.** Input latency and how to measure it; spatial scrolling with an analogue stick; how a TV library is laid out and why the folder names the show; scheduling background work without hurting the foreground; why tests passing is not the same as the app being usable.

---

### Phase 17 — Recommendation Engine
**Depends on:** 15, 16. **Sessions:** 2–3.

**Goal.** Recommendations that are right, that go beyond the obvious, and that can be explained.

**Deliverables.** **Layer 1 — content-based**: similarity in embedding space against each taste mode, filtered and boosted by the explicit axes from Phase 15. **Layer 2 — item-item collaborative filtering**: precompute an item-item similarity matrix offline from MovieLens (and AniList/IMDb rating signals), shipped or built during ingestion, giving genuine "people who loved this also loved" signal with no server and no other users. Handle the popularity bias that raw co-occurrence produces — normalise so that a beloved obscure film can surface above a mediocre blockbuster. **Layer 3 — the hybrid ranker**: blend both signals with candidate generation (retrieve ~1,000 candidates cheaply, rank precisely), apply diversity constraints (maximal marginal relevance so a rail isn't eight films by one director), availability weighting (something you can actually watch right now ranks higher), and freshness. **Explanations**: every recommendation carries a human-readable reason grounded in the model ("Because you finished three Béla Tarr films", "Loved by people who share your taste in 1970s political thrillers"). Cold-start handling for items with no ratings. **Staying current** (ADR-0054): on every launch, after the catalogue check, the core titles without a meaning vector (what it added, and what the published file left out), most-voted first and 2,000 a launch, get a synopsis (TMDB with the profile's key, AniList for anime, else Wikipedia through Wikidata) and a vector; AniList's community recommendations (anime, no key) and TMDB's recommendations (films and series, the profile's key) stand beside MovieLens in the neighbour graph, marked by source and asked again when a week old; the matrix is built from MovieLens' newest release and rebuilt when GroupLens publishes a new one (ml-25m stays the fixed evaluation set); a title nobody has rated gets neighbours by meaning and by shared people the day it arrives; IMDb's daily votes give the ranker what is rising; the rails are ranked again after each step, and Settings says when each source last updated. `fixtures/recommender/` and the recommender eval harness.

**Exit criteria.**
- [ ] Recall@20 beats a popularity baseline by > 40% **relative** on a held-out split — i.e. `(recall_model / recall_baseline) - 1 > 0.40`, not 40 percentage points.
- [ ] Catalogue coverage > 15% — the recommender does not only ever surface the same 2,000 films.
- [ ] Intra-list diversity meets the documented target; no rail is dominated by one director, franchise, or year.
- [ ] Every recommendation has a truthful explanation.
- [ ] Ranking 1,000 candidates completes in < 150 ms on Tier 0.
- [ ] Case study written with real numbers.
- [ ] A title the catalogue gains at a launch can be recommended on that same launch with a truthful reason, and each source (catalogue, meaning, MovieLens, AniList, TMDB) says when it last updated.

**Learning note.** Collaborative versus content-based filtering; the item-item matrix and why it works without other users; popularity bias and how to correct it; candidate generation versus ranking; maximal marginal relevance; Recall@K and coverage.

---

### Phase 18 — Discovery Engine
**Depends on:** 17. **Sessions:** 2.

**Goal.** The thing that makes this app worth using: recommendations that are *surprising and right*.

**Deliverables.** **Surprise me** (ADR-0043, ADR-0056): one button, a text button in the top bar just left of Search, and a pad shortcut (RT), that picks a film the viewer will probably like, from their taste and their sources, and opens it ready to play. **Ratings for any title** (ADR-0056, the author's answers): Letterboxd-style half stars, 0.5 to 5, no reviews; a show rated season by season, the show showing the average of the seasons rated ("your average"); stars and watching both count in the taste model; rated from the title page (a row of stars under the title and year; beside each season's header for a show), any card's menu, the end card and a rate-a-batch screen (opened from the taste page and from a Home card while a profile has fewer than ten ratings); filled stars oxblood. **Continue watching** (ADR-0056): any title can be removed from it (hidden, its place kept, back only if played again) from the card's menu, an × on hover and the title page; the line under the row is gone. **Mood shelves** (ADR-0043): rows by mood ("Slow and beautiful", "Tense, under 100 minutes") built from the semantic index, not genres, offered to Home's rails. A **contextual bandit** over recommendation strategies. Arms include: safe-familiar, adjacent-stretch (one axis away from a taste mode), cross-mode bridge (something sitting between two of the user's clusters), blind-spot (a well-regarded region of the catalogue the user has never touched — a country, a decade, a movement), canon-gap (acclaimed work the user's taste predicts they'd like but hasn't seen), and deep-cut (highly-rated obscurity matching a taste mode). Reward signal from actual outcomes: played, completed, abandoned-early, watchlisted, dismissed. **The exploration budget**: a user-facing "Comfort ↔ Adventure" slider setting the baseline, adapted by the bandit based on how the user actually responds — finish the difficult ones and it pushes further; bail repeatedly and it eases off. Rails are labelled with honest intent, and the labels are part of the product: *"Because you loved Stalker"*, *"A stretch — but we think you're ready"*, *"Your blind spot: Iranian New Wave"*, *"Beloved by people like you, seen by almost no one"*, *"You've never watched anything from 1974"*. A dismissal mechanism ("not for me", "not right now", "already seen") that feeds back properly. Guard against degenerate behaviour: never recommend the same item in two rails; never let one strategy dominate; enforce a minimum exploration floor so the model can't collapse into a bubble even if the user always picks the safe option. **Countries and movements** (ADR-0055): the IMDb datasets carry neither, so the hourly check asks Wikidata, by IMDb id, where each title comes from (P495) and which film movement it belongs to (P135): what profiles have met first, then every title with 1,000 votes, most voted first. A label may say "never" of a country or a movement only once every title the profile met has been asked.

**Exit criteria.**
- [ ] The bandit demonstrably shifts its strategy distribution in simulation when reward patterns change.
- [ ] The exploration floor holds: even a maximally-conservative simulated user still receives genuine discovery.
- [ ] Rail labels accurately describe why each item is there.
- [ ] Novelty metric (mean inverse popularity of recommendations) meets its target while relevance is maintained.
- [ ] The author tests it on their own taste and finds at least three films they hadn't heard of and want to watch. **This is the real acceptance test.**
- [ ] Case study written — this is the flagship one.

**Learning note.** Multi-armed and contextual bandits; the exploration/exploitation trade-off; Thompson sampling or UCB, whichever is used, explained properly; why filter bubbles are an optimisation failure, not an inevitability; how to evaluate serendipity.

---

### Phase 19 — Browsing Surfaces
**Depends on:** 18. **Sessions:** 4–5.

**Goal.** Home, Films, and TV Shows become the beautiful, navigable front of the whole system, and the whole app is brought to one design standard before the phase closes.

**Deliverables.** **Idle in TV mode** (ADR-0043): after 5 minutes, an ambient screen (a slow slideshow of artwork, or typographic title cards without artwork, with the clock); any button returns where the viewer was. **No launch intro** (ADR-0043): the first painted frame is Home. **Leaving the player** (ADR-0044): the picture shrinks (about 350 ms, a critically damped spring) into the tile it was launched from while the page fades in behind it; with no tile on screen it shrinks to the centre and dissolves; reduced motion makes it a 200 ms dissolve. **Shared-element motion** (ADR-0044): a poster grows into its film page and the page's artwork into the player, inside `src/design-system/focus/`. **Seamless resume** (ADR-0044): relaunching restores the page, its scroll and focus, and offers the film at its position; after a crash the same state returns and the crash is said plainly, once. **Home**: Continue Watching first (with progress, next episode, and a remove option), then adaptive rails generated by the discovery engine, ordered by predicted engagement, with an optional hero for a single strong recommendation. **Films** and **TV Shows**: Continue Watching scoped to that kind, then browsable structure — by genre, decade, country, language, director, movement, collection, awards, and curated lists — with real filtering and sorting. **Every rail has a "see all"** that opens a proper browsable grid with filters, honouring the anti-pattern rule that nothing is more than three interactions from Home. Detail pages: hero artwork, synopsis, cast and crew with links, ratings, availability badges (local / streamable / downloadable, with quality and language), episode lists with progress for series, related and "more like this", and a prominent play button with the language and quality selectors from Phase 9. Hover previews: muted, 400 ms dwell, still-frame-then-motion, disableable. A Live Channels tab with an honest, well-designed empty state pointing to Phase 25. **The TV billboard** (ADR-0042): the top of Home is a typographic billboard for the focused or featured film — title in the display face, year, director, one line of why — and behind it **the focused film's full artwork backdrop** when the user has a TMDB key, cross-fading as focus moves; with no key, a dim tint (designed first, since it is the default). Everything virtualised, everything keyboard-navigable, everything at 60 fps.

**The final design overhaul** (ADR-0037). The phase ends by bringing **every** surface to one standard: Home, Films, TV Shows, Watchlist, Live, Search, Settings, Downloads, the detail page, and every empty, loading and error state. In order:
1. **The masthead** (§9.4), if it has not already been built ahead of the phase: tabs on top, a labelled Search button, the left rail and its collapse state removed.
2. **Mockups before code** (ADR-0023's rule): static HTML with real catalogue data, two interpretations of the masthead, Home, Films and a detail page, each shown **with no artwork first** and with artwork second. The author chooses before any surface is built.
3. **The artwork-free state is the primary state.** A default install has no TMDB key and so no artwork (ADR-0013). The typographic card must hold a whole page, with sizes varied by editorial weight, and every page is judged in that state first.
4. **No placeholder survives.** The "PHASE NN" pill screens are removed; an honest empty state is still a designed one.
5. **A design lint in CI** that fails on what §9.0 bans and code can detect: shadow utilities, radii other than 0 and 2px, `backdrop-blur`, decorative gradient utilities, Tailwind's default palette names, and colour classes that resolve to no token — everywhere except `src/design-system/focus/`, the one scoped exception (ADR-0042).
6. **Motion as a finish**: 180ms page changes, an active-tab underline that moves rather than jumps, and an opacity-only fallback under `prefers-reduced-motion`.
7. **A screenshot review set**: `tools/shots` captures every surface at 1024×640 and 1920×1080, with and without artwork, and the author reviews it against §9.0's test.

**Exit criteria.**
- [ ] Home renders in < 800 ms on Tier 0 with 20 rails.
- [ ] Anything in the catalogue is reachable in ≤ 3 interactions from Home.
- [ ] Every rail's "see all" goes somewhere genuinely useful.
- [ ] Full keyboard navigation across all browsing surfaces, including the masthead's tab order: wordmark, destinations, Search, Downloads, Settings, then content.
- [ ] The masthead fits at the 1024×640 minimum window with every destination, Search, Downloads and Settings visible, measured by `tools/uiaudit`.
- [ ] Search is reachable from every surface by the visible Search button and by `/`.
- [ ] No destination or state shows a placeholder screen.
- [ ] Every screen is usable with an Xbox controller alone, search included through an on-screen keyboard built for the D-pad (ADR-0041), in TV mode with the focus language of ADR-0042.
- [ ] Home's billboard shows the focused film's artwork backdrop with a TMDB key and the designed tint without one, cross-fading in under 300 ms as focus moves, at 60 fps.
- [ ] The design lint passes in CI, and each of its rules has been seen to fail.
- [ ] Leaving the player shrinks the picture into its tile at 60 fps, measured in the real window, and reduced motion replaces it with a dissolve (ADR-0044).
- [ ] Relaunching, including after a forced crash, returns to the same page, scroll, focus and film position (ADR-0044).
- [ ] The author signs off the screenshot review set (every surface, both sizes, with and without artwork) against §9.0's test: `manual: <what they reviewed and said>`. This set supplies the README's screenshots.

**Learning note.** Virtualised rendering; how rail ordering is itself a ranking problem; why hover previews are a performance trap; information architecture; why a design lint can catch the banned list but never the §9.0 test.

---

### Phase 20 — Watchlist and External Sync
**Depends on:** 19. **Sessions:** 1–2.

**Goal.** The watchlist becomes a tool a cinephile actually uses, connected to the services they already use.

**Deliverables.** **Watch stats** (ADR-0043): a private page of hours watched, the directors and decades the viewer returns to, and their year in film; nothing leaves the PC. Watchlist with multiple named lists, drag-and-drop ordering, priority, notes, and tags. Smart views: "available now", "hard to find", "short enough for tonight", "leaving soon" where determinable, "matches your current mood". Availability tracking — the watchlist knows what has become newly available and surfaces it. **Two-way sync**: Trakt (watch history, ratings, collection, and live scrobbling during playback), Letterboxd (CSV import and export — no public write API), IMDb ratings export import, MAL/AniList (import and export, with anime list status mapping). Conflict resolution rules for two-way sync, documented and tested. Sync status UI showing what synced, when, and any conflicts.

**Exit criteria.**
- [ ] Trakt scrobbling correctly marks items watched at the right threshold.
- [ ] A round-trip Letterboxd export → import → export preserves all data.
- [ ] Sync conflicts are detected and resolved per the documented rules, never silently losing data.
- [ ] Smart views return sensible results on a real watchlist.
- [ ] Sync failures degrade gracefully and never block the app.

**Learning note.** OAuth device flow; two-way sync and conflict resolution; why sync is harder than it looks; idempotency.

---

### Phase 21 — Windows Platform Integration
**Depends on:** 12, 19. **Sessions:** 2–3.

**Goal.** It stops feeling like a web app in a window and starts feeling like a Windows application.

**Deliverables.** **Voice search** (ADR-0043): the TV keyboard's voice key, using Windows' own offline speech recognition on every tier and Whisper instead on Tier 2; nothing leaves the PC. **Explorer context menu**: right-click any video file → "Play in sin-e-phile" / "Add to library" (registered properly, and cleanly removable). **File associations**: optional handler registration for `.mkv`, `.mp4`, `.avi`, `.mov`, `.webm`, and — importantly — the `magnet:` protocol, so a magnet link clicked anywhere opens sin-e-phile. **Watched folders** with live `ReadDirectoryChangesW` monitoring (from Phase 12), surfaced properly in Settings. **Taskbar and shell**: jump list with Continue Watching entries and quick actions; taskbar progress during downloads; thumbnail toolbar with playback controls; **System Media Transport Controls** so keyboard media keys, the Windows volume flyout, and Bluetooth remotes all control playback with correct now-playing metadata and artwork. **Deep shell integration** (the ambitious part): an Explorer thumbnail/preview handler for library files, rich property columns (title, year, watched status, rating), and watched/unwatched icon overlays on library folders. Single-instance enforcement with argument forwarding. Optional start-with-Windows. Proper high-DPI and multi-monitor handling. Windows notifications for completed downloads and newly-available watchlist items.

**Exit criteria.**
- [ ] Every registration is cleanly reversible; uninstalling leaves no orphaned registry entries. Verify this.
- [ ] Media keys control playback with correct metadata in the Windows volume flyout.
- [ ] Clicking a magnet link in a browser opens sin-e-phile and starts resolving.
- [ ] Icon overlays appear in Explorer for library files. (If the overlay-handler slot limit blocks this, document the limitation honestly and ship the rest.)
- [ ] Correct rendering at 100%, 150%, and 200% DPI, and across two monitors with different scaling.

**Learning note.** Windows shell extensions and COM; the registry and why cleanup matters; SMTC; DPI awareness; the shell icon overlay limit and why so many apps fight over it.

---

### Phase 22 — Performance Engineering and the Low-End Path
**Depends on:** 19 (21 optional). **Sessions:** 2.

> Phase 21 is a *soft* dependency: with no shell integration built, there is simply no shell-integration cost to profile. This keeps Tier B (Appendix E) reachable without Tier C.

**Goal.** Meet every budget in Section 2.3 on a genuinely weak machine.

**Deliverables.** Profiling of every hot path — startup, search, home render, playback start, library scan, recommender ranking — with before/after numbers recorded. Startup optimisation: lazy module initialisation, deferred index loading, a fast path to first paint. Memory: audit every cache, add explicit budgets and eviction, verify no leaks over a long session. Database: query plan review, index audit, batching, prepared-statement reuse. Frontend: bundle analysis and code splitting, render profiling, memoisation where measured (not speculatively), image decode off the main thread. Tier 0 path fully implemented and *tested on real constrained hardware or a hard-constrained VM* — 4 GB RAM, 2 cores, no hardware decode. Benchmarks added to CI with regression thresholds so performance can't silently rot. A `docs/PERFORMANCE.md` recording every budget, current measurement, and how it was achieved.

**Exit criteria.**
- [ ] Every budget in Section 2.3 met on the constrained test configuration.
- [ ] No memory growth over a 4-hour session with continuous playback.
- [ ] Idle memory is measured over the whole process tree, WebView2's processes included, in the release build, and meets §2.3 (ADR-0044).
- [ ] CI fails on a > 10% regression in any tracked benchmark.
- [ ] The Tier 0 experience is genuinely good, not merely functional — verified by the manual test plan.

**Learning note.** How to profile rather than guess; where time actually goes in a desktop app; caching and eviction; why premature memoisation in React makes things slower; regression testing performance.

---

### Phase 23 — Vision Layer (Tier 2)
**Depends on:** 11. **Sessions:** 1–2.

**Goal.** The pause overlay knows who is on screen.

**Deliverables.** On pause (Tier 2 only): capture the current frame, run face detection, generate embeddings for detected faces, and match against embeddings precomputed from the title's cast photos (Wikidata's portraits on Wikimedia Commons, with no key, and TMDB's with the profile's own key; ADR-0064; only the embeddings are kept, per title, computed lazily on first play). The overlay shows the face cut from the paused frame, never a published photo; the frame is not kept or sent. Show the matched actors prominently in the overlay with character names, with the full cast still available below. All models via ONNX Runtime; a small face detector plus a face-recognition embedding model, both quantised. Strict budget: the whole pass must complete in under 400 ms or it is abandoned and the overlay shows the full cast list. Confidence threshold — showing the wrong actor is worse than showing none. Models are an optional download, not bundled, with a clear size and purpose shown before downloading. Graceful and complete absence on Tier 0 and 1.

**Exit criteria.**
- [ ] Correct identification on a hand-checked set of 50 paused frames across varied films, lighting, and eras.
- [ ] The pass never blocks the UI and never exceeds 400 ms.
- [ ] Wrong identifications are rarer than 2% — below-threshold matches show nothing rather than guessing.
- [ ] Tier 0 and Tier 1 users see a well-designed cast panel with no hint anything is missing.
- [ ] Models are optional and the app is fully functional without them.

**Learning note.** Face detection versus face recognition; embeddings again, this time for images; why the confidence threshold matters more than the accuracy number; running ONNX models in Rust.

---

### Phase 24 — Binge Intelligence
**Depends on:** 11, 12. **Sessions:** 1–2.

**Goal.** Watching a series feels as smooth as it does on a commercial streamer.

**Deliverables.** **Intro detection** by audio fingerprinting across episodes of a season — find the common segment, and offer a "Skip Intro" button positioned exactly right. **Recap detection** using the same approach plus subtitle heuristics. **Credit detection** via scene-change and audio analysis, driving a next-episode prompt that appears at the right moment rather than a fixed offset from the end. Chapter extraction from container metadata where present, generated where not. Seamless next-episode transition: prefetch and pre-buffer the next episode during the current one's credits so it starts instantly. Binge state: remembering where you are in a series across sessions and profiles. "Skip intro" preference learned per user — someone who never skips stops being asked.

**Exit criteria.**
- [ ] Intro detection is accurate to within 2 s on a test set of 10 series across different runtimes and structures.
- [ ] Next episode starts in < 1 s when prefetched.
- [ ] Detection runs in the background without affecting playback.
- [ ] Failures are silent — no intro detected means no button, never a wrong button.

**Learning note.** Audio fingerprinting; finding a common subsequence across files; scene-change detection; prefetching and its memory cost.

---

### Phase 25 — Live Channels
**Depends on:** 19. **Sessions:** 2.

**Goal.** The fifth tab becomes real.

**Deliverables.** M3U and M3U8 playlist import from a user-supplied URL or file; Xtream Codes credential support. XMLTV EPG parsing with a full programme guide UI — a proper timeline grid, not a list. Channel logos, categories, country grouping, and search. **No live service is built in** (ADR-0065): the three free ones once planned here (Pluto TV, Samsung TV Plus, Plex) do not allow another app to use them, so the page starts empty and adding a playlist is one field. One that publishes a way in for other apps can be added by an ADR that quotes it (ADR-0010). **The `iptv-org` index is not bundled**: it is a URL the user pastes like any other, which is cleaner and consistent with §2.1's rule that no default URL ships. HLS playback through libmpv with adaptive bitrate, the app choosing the size because mpv does not (ADR-0066). Channel favourites and recents. Recording to disk with scheduling from the EPG. Time-shift and pause-live where the stream supports it. Integration with the taste model so live content participates in recommendations where metadata allows.

**Exit criteria.**
- [ ] A user-supplied M3U with 5,000 channels imports and browses smoothly.
- [ ] EPG parses and displays correctly with a usable timeline.
- [ ] Channel switching takes < 3 s.
- [ ] Recording works and produces a file the local library correctly identifies.
- [ ] Dead channels are detected and marked rather than hanging.

**Learning note.** HLS and adaptive bitrate; XMLTV; why live streams break differently from files.

---

### Phase 26 — Manga and Comics
**Depends on:** 3, 5, 17. **Sessions:** 2–3.

**Goal.** The unified taste model extends to reading, using the generic data model built in Phase 3 — with no schema migration.

**Deliverables.** A sixth navigation destination, **Reading**. Format support: CBZ, CBR, CB7, PDF, folders of images, **EPUB** (fixed-layout comics in the comic reader; reflowable books and light novels in a typographic reader with font, size, margins, line height, night and sepia themes, and chapter navigation), and **MOBI and AZW3**, DRM-free only — DRM is never removed or circumvented (ADR-0044). A reader UI with single page, double page, and webtoon continuous-scroll modes; **Guided View**, panel by panel with a smooth zoom to each, panels detected automatically and falling back to page view where detection is unsure; right-to-left support for manga; zoom and pan; page-fit modes; and a genuinely good keyboard and mouse experience. **The controller reads as well as it browses** (ADR-0044): A turns or steps, LB/RB move by page, the triggers by chapter, the right stick zooms and pans, the left stick scrolls a webtoon, B returns to the shelf, Menu opens the reader's options; the bar is Webtoon, Marvel Unlimited and ComiXology. Progress tracking per chapter and per volume. Local library scanning and matching for comics and manga files, reusing the Phase 12 machinery with a reading-specific parser. Metadata from Wikidata and Wikipedia (ADR-0067: AniList's terms forbid holding its catalogue, and a chapter site's is a source by the back door); AniList reading-list sync with the person's own access, and MyAnimeList's reading list from its exported file. Online sources via the same `SourceBackend` protocol, which gains a `chapter` kind: a source says once which parts of a work it has, and answers for one with its pages or a file (ADR-0068). None is shipped, named or suggested. The reader is just another consumer of the resolver. The taste model, recommender, and semantic search extended to reading with no architectural change, delivering genuine cross-media recommendations ("you loved this manga; here's the anime, and here's a live-action film with the same preoccupations").

**Exit criteria.**
- [ ] All listed formats open correctly, including malformed archives, without crashing.
- [ ] Webtoon continuous scroll is smooth at 60 fps on Tier 0.
- [ ] **No database migration was required** — proving the Phase 3 design was right.
- [ ] Cross-media recommendations work and are demonstrably sensible.
- [ ] Reading progress syncs to AniList.
- [ ] EPUB (fixed and reflowable), MOBI and AZW3 open correctly; a DRM-protected file is refused with a plain message, never decrypted.
- [ ] Guided View steps through panels on a fixture set with its detection accuracy measured and recorded, and falls back to page view where unsure.
- [ ] Every reading surface and mode is usable with an Xbox controller alone.

**Learning note.** Why the generic data model in Phase 3 paid off here; archive formats; image decoding and memory in a long scroll; cross-domain recommendation.

---

### Phase 27 — Connected Playback
**Depends on:** 11. **Sessions:** 2.

**Goal.** Playback leaves the desktop.

**Deliverables.** **DLNA/UPnP renderer discovery** and casting, with the app as a full remote (transport controls, seek, track selection). **Chromecast** support via the Cast protocol, with conversion by the shipped libmpv where the receiver doesn't support the source (ADR-0070), and only then. A local HTTP serving layer so a cast device can pull from the torrent stream. **Watch Together**: synchronised playback with a friend, directly between the two PCs, or by a tiny optional self-hosted relay when no way between them is open (ADR-0071; no mandatory server), with play/pause/seek sync, drift correction, and text chat. A join-by-link or join-by-code flow.

**Exit criteria.**
- [ ] Casting works to at least one real DLNA renderer and one Chromecast.
- [ ] Transcoding engages only when required, and is documented.
- [ ] Watch Together keeps two clients within 500 ms of each other over a 90-minute film.
- [ ] Watch Together degrades gracefully when a peer disconnects.
- [ ] No mandatory server component was introduced.

**Learning note.** DLNA/UPnP discovery; the Cast protocol; transcoding versus remuxing; a sealed connection from a shared secret; clock synchronisation and drift correction.

---

### Phase 28 — Hardening, Packaging, and Portfolio Finalisation
**Depends on:** everything. **Sessions:** 2–3.

**Goal.** Turn a working app into a project that gets someone hired.

**Deliverables.** A full error-handling audit — every failure path produces a clear, actionable message, never a raw error or a silent failure. Offline behaviour audit across every screen. A first-run experience audit with fresh eyes. Accessibility pass: keyboard completeness, focus order, screen-reader labels on the browsing surfaces, contrast re-verification. A security review: addon manifest validation hardening, path traversal in library scanning, the local HTTP server bound to loopback only with a per-session token, safe handling of all untrusted input. A dependency licence audit with the results documented and the GPL obligations satisfied. **An unsigned release** (ADR-0044): the README and download page say what Windows SmartScreen shows on first launch and why. **No pre-built catalogue is ever distributed**: the IMDb datasets are for personal, non-commercial use and MovieLens limits redistribution, so each installation builds its own on first run. `cargo audit` and `npm audit` clean, wired into CI.

**Then the portfolio work, which is the point:**
- README finalised: hero screenshot, demo GIF, the "what makes this interesting" section rewritten to be genuinely good, accurate feature list, honest limitations section.
- A 2–3 minute demo video: search → discovery rail → play → pause overlay → subtitle sync → local library match → download advisor.
- All five case studies complete, with real numbers from the eval harnesses.
- `docs/HOW_IT_WORKS.md` complete and readable end to end by someone who has never seen the project.
- `docs/INTERVIEW_PREP.md` complete, including honest weaknesses.
- Architecture diagrams regenerated and accurate.
- A `docs/ROADMAP.md` of what would come next — signals judgement, not just execution.
- Repository presentation: description, topics, pinned, a clean commit history, tagged phase releases.

**Exit criteria.**
- [ ] A stranger can read the README and understand what this is and why it's hard, in under three minutes.
- [ ] Every eval harness has published, current numbers.
- [ ] The author can answer every question in `INTERVIEW_PREP.md` without notes. **This is the real exit criterion for the entire project.**
- [ ] Fresh-clone build succeeds on a clean Windows machine following only `docs/SETUP.md`.
- [ ] Section 2.1 verified once more: no source URLs, indexer names, or catalogues anywhere in the repository or its history.
- [ ] The release artefact contains no catalogue database or dataset file, verified by listing it (ADR-0044).

**Learning note.** How to present technical work; what employers actually read; why naming your own project's weaknesses is a strength.

---

## 16. Appendices

### A. Phase Dependency Graph

Regenerated from the `Depends on:` line of each phase, which is authoritative. Where this diagram and a phase header disagree, **the header wins and the diagram is wrong** — fix the diagram.

```
0 ──→ 1 ──┬──────────────────→ 2 ─────────────────────────┐
          │                                               │
          └→ 3 ──┬──→ 4 ──→ 5 ────────────┬───────────────┤
                 │                        │               │
                 └→ 6 ──→ 7 ──────────────┴→ 8 ◄──────────┘
                                             │   MILESTONE
                     ┌───────────┬───────────┼───────────┐
                     ↓           ↓           ↓           ↓
                     9          10          11          12
                     │           │           ↑           │
                     │           └───────────┤           │
                     └───────────────────────┘           │
                     │        (11 needs 8, 9, 10)        │
                     └────────────┬──────────────────────┘
                                  ↓
                                 13   (needs 7, 9, 12)


  3 ─┬─→ 14 ──→ 15 ──→ 16 ──→ 17 ──→ 18 ──→ 19 ─┬──→ 20
  5 ─┘                                           ├──→ 21 ──┐
                                                 ├──→ 22 ◄─┘  (21 optional)
                                                 ├──→ 24      (also needs 11, 12)
                                                 ├──→ 25
                                                 └──→ 26      (also needs 3, 5, 17)

  11 ─┬──→ 23
      └──→ 27

  28 ← everything (run it whenever you stop — see Appendix E)

  16 (Ready to Watch) was inserted by spec 4.0.0 (ADR-0045); phases after it moved up by one.
```

**Corrections made in this regeneration.** Phase 8 depends on **5 and 7**; the previous diagram implied a hard `2 → 8` edge that no phase header states (Phase 2 is a practical prerequisite for a good-looking Phase 8, not a declared one). Phase 14 depends on **3 and 5**; the previous diagram drew `14 → 15 → …` as a disconnected root. Phase 22 depends on **18, with 20 optional** (see its header). Phases 23 and 27 depend on **11**; 23 on **11 and 12**; 25 on **3, 5 and 16**.

Phases 9–13 can be reordered if a session's energy suits one better. Phases 23–27 are genuinely independent of one another and can be tackled in any order, or deferred indefinitely without harming the project — 27 is reachable from 21.

### B. What "done" means

A phase is complete when: every exit criterion is met with evidence recorded in `PROJECT_STATE.json`, **or carried to a named later phase** (below); all tests and lints pass; the phase retrospective is written; the learning note is written and the author has confirmed they understand it; `HOW_IT_WORKS.md` and the README reflect the new capability; and the branch is merged and tagged.

**The author confirming they understand the learning note is a hard gate.** If they don't, the phase is not done — rewrite the note or simplify the code.

**Carrying a criterion** (ADR-0036). A built phase may close with a criterion unmet only if that criterion records `carried_to_phase` (a later phase that is neither complete nor skipped), `carried_reason` (why it can't be met here, at least 40 characters) and its **measured** state as `evidence`. "Deferred" is not evidence; "nDCG@10 0.0472, `eval search --report`, 21d0b23" is. §10.8 is unchanged: every criterion, met or carried, carries an artefact. The receiving phase must meet it or carry it again with a new reason, and a criterion carried twice is a warning the author should see. The schema and `tools/state/validate_state.py` enforce the shape; only the author can judge whether a reason is honest.

### C. Standing rules for every session

1. Read `SPEC.md` first. It outranks memory.
2. Verify state against the repository, not against the state file.
3. Plan before implementing, record the plan, and proceed (ADR-0040). Stop only for ADR-0040's reserved decisions.
4. Small commits, conventional messages, always buildable `main`.
5. No source URLs, indexer names, or catalogues. Ever. Anywhere.
6. Explain unfamiliar concepts as they're introduced, in the learning note.
7. Never expand a phase's scope silently.
8. Update state after every subtask, not just at the end.
9. When choosing between clever and clear, choose clear.
10. When something is genuinely uncertain, say so. If the wrong guess could hurt the app, ask; otherwise take the better-reasoned option, record it, and say that you did.
11. Measure before optimising; record the numbers.
12. If a phase's exit criteria can't be met, say so and explain why rather than redefining them.
13. Evidence, not opinion (§10.8). Three attempts then escalate (§10.9). Amend the spec before deviating from it (§2.8).

### D. Risk register

Maintained in `docs/RISKS.md` from Phase 0. Reviewed at the start of any phase whose risks it names. Each has a **trigger** — the observable condition that means the fallback should be taken — decided in advance, so the decision isn't made while frustrated at 2am.

| # | Risk | Likelihood | Impact | Mitigation | Fallback if triggered |
|---|---|---|---|---|---|
| **R1** | **libmpv cannot be cleanly embedded in a Tauri v2 window.** Rendering a native video surface with a webview UI over it is the single fiddliest integration in this project. | Medium | Severe — Phase 8 and everything downstream | Spike A in Phase 1, before anything depends on it. Two approaches tried. | In order: (a) child window positioned and clipped under the webview; (b) libVLC, which has friendlier bindings; (c) HTML5 `<video>` with FFmpeg remuxing, accepting the codec limitations. Each is an ADR. |
| **R2** | **librqbit's streaming control is insufficient** to build the Phase 7 deadline scheduler. | Medium | Severe — the "8 seconds to first frame" promise | Spike B in Phase 1 measures real numbers and audits the API surface. | libtorrent-rasterbar via FFI. Costs a C++ toolchain and binding work, roughly a week, but it is the proven path and every serious client uses it. |
| **R3** | **ONNX Runtime is painful to build on Windows, or too slow on Tier 0.** | Low–Medium | **Moderate/Severe** — semantic search and the taste model. Raised from Moderate by ADR-0015: query embedding now runs on *all* tiers, so an unusable `ort` breaks semantic search everywhere, not only on Tier 0. Spike C gates Phase 5. | Spike C in Phase 1 measures latency and memory on the dev machine, then on a constrained VM. | Ship precomputed embeddings for the whole catalogue and never embed on device (already the Tier 0 design). New items get embeddings on next catalogue refresh. Semantic search survives; on-the-fly embedding of free-text queries would need a smaller model or a hash-based fallback. |
| **R4** | **Catalogue ingestion is far larger or slower than expected** — IMDb plus TMDB plus MovieLens is a lot of data. | Medium | Moderate — first-run experience | Measure in Phase 4 before committing to a shape. Scope by a vote/popularity threshold rather than ingesting everything. | Tiered catalogue: ship a core index of ~200k well-known titles, fetch the long tail live on demand and cache. The "vastest library" promise is met by the source layer, not by the local index. |
| **R5** | **Windows shell integration hits platform limits.** Windows 11 context-menu entries require a packaged (sparse MSIX) app; icon overlay handlers are limited to roughly 15 slots system-wide and cloud-storage apps have already taken them. | **High** | Low — these are enhancements | Research the constraints in Phase 21 *before* implementing, not after. | Ship the legacy context menu (still reachable via "Show more options"), or produce a sparse package purely for shell registration. Drop icon overlays and document why — knowing *why* a platform limit exists is itself a good interview answer. |
| **R6** | **Subtitle alignment doesn't reach 90%** on the fixture corpus. | Medium | Low–Moderate | Build the corpus first, in Phase 10, so the target is measured rather than assumed. | Lower the target *with evidence*, and lean harder on the embedded-track path (which is already the primary route and needs no alignment at all). Report the honest number in the case study — a measured 76% with an explanation beats an unverified claim of 95%. |
| **R7** | **The project is abandoned partway.** 29 phases is months of solo work. This is the most likely failure mode of all, and it is not technical. | **High** | Severe | The Tier structure in Appendix E: every tier is a legitimate stopping point that still produces a portfolio project. Phase 8 is demoable. Phase 19 is a complete product. | Stop at a tier boundary, run Phase 28's portfolio work against what exists, and ship it. **A finished Tier B project beats an abandoned Tier D one, always.** |
| **R8** | **Dependency drift over a long project** — a crate is abandoned, a breaking release lands, an API's free tier changes. | Medium | Low–Moderate | Lockfiles committed. `cargo audit`/`npm audit` in CI. The cold-resume ritual (§10.11) checks for drift after a gap. | Pin the working version and defer upgrading. Never upgrade a dependency mid-phase for its own sake. |
| **R9** | **The author falls behind and stops understanding the code** — at which point the project has failed at its actual purpose even if the app works. | Medium | **Severe** | The active understanding gate (§10.10). Learning notes as a hard deliverable. The 400-line explanation rule. | Stop feature work entirely. Spend a session or more on a code tour and a rewrite of the weak learning notes. Simplify implementations that can't be explained. This is always worth doing over adding a feature. |
| **R10** | **The §2.1 posture erodes** — a source URL appears in a fixture, a doc example, or a "temporary" default across dozens of sessions. | Medium | **Severe** — takedown, and the portfolio piece disappears | The automated posture guard (§12.5), scanning working tree *and* history, in CI and pre-commit, verified in Phase 0. | Remove, rewrite history before pushing, and strengthen the denylist. Never suppress the guard. |

### E. Tiers — where you can legitimately stop

Not all 29 phases are equal, and pretending otherwise is how projects die at phase 20. Each tier boundary is a real stopping point.

**Tier A — Vertical slice (Phases 0–8).**
Search for a film, press play, watch it, from a local file or a configured source. You have something to show a person. Not yet a portfolio project, but proof the hard parts work.

**Tier B — The product (Phases 9–19, then 22, then 28).**
Intelligent source selection, subtitles that sync themselves, the full player with the pause overlay, the local library matcher, the download advisor, profiles and onboarding, the taste model, the recommender, the discovery engine, all the browsing surfaces, performance work, and the portfolio finalisation.

**This is the project.** If you complete Tier B and stop, you have a genuinely impressive, complete, coherent piece of work with measured results and five case studies. Everything after this is breadth, not depth. **Treat Tier B as the definition of done and everything beyond it as a bonus.**

**Tier C — Depth (Phases 20, 21, 24).**
External sync, Windows platform integration, binge intelligence. Each meaningfully strengthens the project. Phase 21 in particular is a strong differentiator, since almost nobody does real shell integration.

**Tier D — Breadth (Phases 23, 25, 26, 27).**
Face recognition, live TV, manga and comics, casting and watch-together. Fully independent of one another; do any, all, or none, in any order. Each is a good self-contained project in its own right.

**Rule:** Phase 28 (portfolio finalisation) is run **whenever you decide to stop**, against whatever exists at that point. It is not the last phase — it is the phase you run when you're done. Run it at the end of Tier B even if you intend to continue; a project that is always presentable is a project you can send to an employer the day an opportunity appears.

---

### F. Improvement backlog (ADR-0046)

Seventy-eight improvements found by reviewing the app as a person uses it (2026-11-16), each scheduled into the phase that already touches the same code. **Rules:**

- An item is a **deliverable of its phase, not an exit criterion**. The phase's plan lists its items, and `tools/phasedoc` prints them in the phase doc.
- At phase close each item is **done** (its commit in the Done column) or **carried** to a named later phase with the reason in the retrospective. Never dropped silently. Filling Done, or moving an item to another phase, is bookkeeping and not an amendment.
- A small item may be built earlier when the same file is already open.
- **⚑** marks a taste call or a change to an earlier decision: shown both ways in Phase 19's mockups, the author chooses, and the default is no change.
- **Constraints win**: no item may breach §2.1, §9.0, a locked technology or a budget. One that would is cut with a note.

Size: **S** one commit · **M** a subtask · **L** several subtasks.

**The player**

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I01 | "Start over" beside "Resume from 42:10", on the film page and on episode rows | 16 | S | 7776473 |
| I02 | Sleep timer: stop in 30, 60 or 90 minutes, or at the end of this episode | 24 | S | c58d719 |
| I03 | "Still watching?" after three episodes played with no input | 24 | S | c58d719 |
| I04 | Night mode: the volume levelled so speech is audible and loud scenes are not, per profile | 24 | S | 5cdadf0 |
| I05 | Per-series memory of the audio track, the subtitle track and the subtitle delay | 24 | S | 5cdadf0 |
| I06 | Two subtitle languages at once | 24 | M | 5cdadf0 |
| I07 | What is buffered shown on the seek bar for streams and torrents; a stall says why (peers, speed against what is needed) and offers "Download instead" | 24 | M | 5cdadf0 |
| I08 | Chapter marks on the seek bar and a chapter list in the panel | 24 | S | c58d719 |
| I09 | A–B repeat | 24 | S | 5cdadf0 |
| I10 | Automatic deinterlacing | 24 | S | 5cdadf0 |
| I11 | "Try the next subtitle": one press when the chosen one is wrong | 24 | S | 5cdadf0 |
| I12 | Play a random episode of a show | 24 | S | 5cdadf0 |
| I13 | A whole season downloaded in one press; optionally the next N unwatched episodes of a followed show kept downloaded, from the user's own sources | 24 | M | 5cdadf0 |
| I14 | The mouse in the player, verified and completed: a click pauses, a double-click is full screen, the wheel is volume, the pointer hides when idle | 19 | S | 3dfc91e |
| I15 | Extras (featurettes, deleted scenes) offered under "Extras" on the film or show's page instead of being left out | 19 | M | 80922aa |
| I16 | A screenshot key, saved to Pictures, with or without subtitles | 21 | S | 4f674a3 |
| I17 | A choice of audio output device, and passthrough to a receiver | 21 | M | d2a5d2d |
| I18 | The display kept awake while playing and allowed to sleep when paused ten minutes, verified with `powercfg /requests` | 21 | S | 01516ce |
| I19 | HDR handled deliberately: passed through on an HDR display, tone-mapped on SDR; the display and decoder probed (D67) | 22 | M | 1bccc0b |
| I20 | A busy sound device does not delay the picture, and the player says the device is in use (D64) | 22 | S | 1cc63b2 |

**The library**

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I21 | Mark watched and unwatched: a film, an episode, a season, a show | 16 | M | 643e750 |
| I22 | A menu on every tile (hold A, right-click, or the Menu key): Play, Start over, Watchlist, Mark watched, Not interested, Show in Explorer, Fix the match | 19 | M | 8c1d11b, 856a79e |
| I23 | Fix a wrong match from the film's own page | 19 | S | 8c1d11b |
| I24 | Pictures without a key: `poster.jpg`, `folder.jpg` or `fanart.jpg` beside the file, cover art inside the file, else a frame from the film | 19 | M | 5960619 |
| I25 | Scan progress in the masthead | 19 | S | 5cf73f7 |
| I26 | `.nfo` files (an IMDb or TMDB id inside) read as the strongest identification signal | 21 | M | 01020af |
| I27 | Library health: duplicates (keep the better copy), episodes missing from a season, files that will not play | 21 | M | 58b2056 |
| I28 | A drive that is not connected shows its films as "drive not connected", not gone; missing files purged after a quiet period (D74) | 21 | S | 6fb7470 |
| I29 | A file holding two episodes is offered for both (D73) | 21 | S | 691ce89 |
| I30 | A show IMDb splits where others do not (D85), mapped with TMDB's numbering when a key is present | 21 | M | a84c65f |
| I31 | Optional rename-and-organise: off by default, a preview first, an undo log | 28 | L | |
| I32 | Library statistics: hours, size by resolution and codec | 20 | S | 8d3cea1 |

**Search**

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I33 | Result rows: the number and the match label padded inside the focus ring | 16 | S | 7776473 |
| I34 | Filter chips under the search field: films, series, in my library, playable now, decade | 19 | M | 1e25582, 8e869a0 |
| I35 | Example searches in the empty search state | 19 | S | 1e25582 |
| I36 | Typo tolerance that works: a weak keyword hit no longer blocks a good fuzzy one (D31), within the budget (D30) | 22 | M | 4800e27 |
| I37 | Exact-title searches skip the embedding (D35); the indices warmed after launch (D34, D82) | 22 | S | 08ec9ac |

**Home and browsing**

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I38 | A "Finish setting up" card on Home until it is done: library, a source, subtitles, downloads; each line opens its setting | 16 | M | 6000ceb |
| I39 | A working Watchlist page now (a grid of what was saved); Phase 20 deepens it | 16 | S | 2cd797f |
| I40 | Films and TV Shows show a simple working grid (the library first, then widely loved) until Phase 19 builds them | 17 | M | 0fc2922 |
| I41 | "Playable now": a rail of public-domain films from the built-in Internet Archive source, so a fresh install can play something at once | 19 | M | 8e869a0 |
| I42 | ~~"I have 90 minutes": a length limit on Surprise me and on Home~~ Removed by the author (ADR-0056) after it was built | 18 | S | |
| I43 | A mark on every tile for "on this PC" and "can stream" | 19 | S | 8c1d11b, 8e869a0 |
| I44 | Home per profile: hide, pin and reorder rails | 19 | M | d4d47f7 |
| I45 | Jump by letter (LB/RB) and by page (LT/RT) in long grids | 19 | S | 58cf1cc |
| I46 | A person's page: the filmography in order, with "seen 4 of 23" | 19 | S | 8c1d11b |
| I47 | Follow a show, and an Upcoming page: new episodes of followed shows by date | 20 | M | 2a854a7 |

**Downloads and the network**

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I48 | A storage rule: keep downloads under N GB, delete watched first, automatically | 21 | S | 5c41ac0 |
| I49 | Seeding rules: by ratio or by time, a default and per download | 21 | S | 9d5323d |
| I50 | Ask before quitting mid-download; optionally keep downloading in the tray | 21 | M | 2a89b1f |
| I51 | Connection health in Downloads: port reachable, DHT nodes, the bound adapter | 22 | S | 9700c1d |
| I52 | Faster torrent starts: DHT state saved sooner and the best copy pre-started (D61, D63); an abandoned swarm removed (D69) | 22 | M | 6c80b28 |
| I53 | Subtitle files inside a torrent used (D70); a stream hashed for subtitle lookup (D71) | 24 | M | 5cdadf0 |

**Settings and the system**

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I54 | A System status page: catalogue age, FFmpeg, libmpv, model files, each add-on, keys, subtitle quota, VPN binding, disk; each line with its fix | 19 | M | 6366893 |
| I55 | Search inside Settings; a one-line explanation of each setting; reset a section | 19 | M | 338f1b7 |
| I56 | Run the first run again from Settings | 19 | S | d4d47f7 |
| I57 | Button hints fade after a few sessions, with a setting to keep them | 19 | S | 464af27 |
| I58 | Back up and restore: one file of profiles, history, ratings, watchlist and settings (never the catalogue); a daily backup kept seven days; an integrity check at launch | 20 | M | 46b5e7b |
| I59 | Private session: watch without recording history or changing taste; hide a title from history | 20 | S | 1af1967 |
| I60 | Import a Netflix viewing-activity CSV, and watched state from Kodi and Jellyfin | 20 | M | dbe4d76, 15f2488 |
| I61 | A share card: a film with your rating, or your year in film, saved as an image | 20 | S | 8d3cea1 |
| I62 | Remap keys and pad buttons | 21 | M | 5e5f95e |
| I63 | Start in TV mode: a `--tv` flag, and when a controller is connected at launch | 21 | S | b299c83 |
| I64 | A pad system menu (hold Menu): switch profile, Settings, exit, sleep or shut down the PC | 21 | S | 57d0d6c |
| I65 | Database care: the planner's statistics counted in full, weekly and when the catalogue grows (`PRAGMA optimize` on exit until Phase 27: its sample misled the planner, A59), a WAL checkpoint on exit, a weekly integrity check | 22 | S | 640c595 |
| I66 | Text size (90–150%) independent of TV mode; a high-contrast option | 28 | M | |
| I67 | Copy a diagnostic report (versions, tier, what was found, last errors, no file names); open the log folder | 28 | S | |
| I68 | An opt-in notice that a newer version exists, off by default | 28 | S | |
| I69 | Interface text in one place, so a translation is possible later | 28 | L | |
| I70 | A demo profile: one press fills the app with public-domain films and sample history, so a reviewer sees a living app in a minute | 28 | M | |

**The look**

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I71 | One title face: the pause panel and the player use the display face, as the film page does | 16 | S | 7776473 |
| I72 | Home's rail descriptors on one line under the rail title | 16 | S | 7776473 |
| I73 | The film page without artwork: a second column of facts (ratings, leading cast, genres, where it plays) so the page is not half empty | 19 | M | 8c1d11b |
| I74 | Every page's skeleton matches its final layout; nothing jumps when content arrives | 19 | S | a378aa8 |
| I75 | Dates and numbers in the viewer's locale; tabular figures for every time | 19 | S | 89e3d29 |
| I76 | ⚑ Typographic cards tinted by kind (film, series, anime) in flat tones | 19 | S | 408c1c5 |
| I77 | ⚑ A true-black option for OLED screens | 19 | S | declined by the author, no change (ADR-0058) |
| I78 | ⚑ A tab hidden until its phase builds it (Live until Phase 25) | 19 | S | declined by the author, no change (ADR-0058) |

**From the author's fix list** (ADR-0049, 2026-11-17: Phase 16 built the usable core; these deepen it)

| ID | Improvement | Phase | Size | Done |
|---|---|---|---|---|
| I79 | Films and TV Shows browsed by decade, country and director; the genres too slow for the votes index today (documentaries, westerns, war) from a genre-and-votes index | 19 | M | 58cf1cc |
| I80 | Backdrops on title pages, from the poster sources (ADR-0052; built in Phase 16, round 9), and with the profile's TMDB key cast photos (posters are built, ADR-0048) | 19 | M | backdrops: Phase 16 (ADR-0052); cast photos 75055c6 |
| I81 | Add-on logos on the add-on cards, fetched by the backend like posters (a monogram stands in) | 19 | S | 87d2faf |
| I82 | TMDB's poster address cached per title on disk (one `find` call per title per session today) | 22 | S | 0a34542 |
| I83 | HEIC and AVIF profile pictures, through Windows' own decoder | 22 | S | 0c9f78e |
| I84 | Two episodes of one season pack downloading at once (D87) | 22 | M | 77536ca |
| I85 | Logs and Downloads follow the data folder the app opened (D88) | 22 | S | b97b94d |
| I86 | The keyless poster switch and the TMDB key as one "Artwork" choice in the first run, after Phase 19's mockups | 19 | S | dcf775f |

---
## Amendments

Every change to this document is recorded here: date, section, what changed, ADR.

### spec_version 4.17.0 — 2026-12-27 (what is anime)

Minor: a source is replaced by one that may be used this way; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A58 | §11, §15 Phase 4 | **What is anime is Wikidata's to say, by number, every week**, not AniList's by name, once. AniList's terms forbid copying its list, and names had made *Bohemian Rhapsody* a series. AniList is asked only about what a person opened or follows: when it airs, over all its seasons. | [0072](docs/adr/0072-what-is-anime.md) |
| A59 | Appendix F, I65 | **SQLite's statistics are counted in full, in the background**, weekly, after an update and when the catalogue has grown, not sampled on exit. The sample said a thousand titles are films where 660,000 are, and Home then took 2 to 6 seconds to find the most voted. The whole count is 5.4 s, no index holding up a write for more than 0.75 s. | none |

### spec_version 4.16.0 — 2026-12-27 (another screen, and a friend)

Minor: how two deliverables are built; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A56 | §15 Phase 27 | **The shipped libmpv converts what a screen cannot play**, not a separate FFmpeg: its encoders are already in the installer, and 2.9 MB is all the room there is. The file is sent as it is whenever the device takes it, and the page says why when it is not. | [0070](docs/adr/0070-another-screen.md) |
| A57 | §15 Phase 27 | **Watch Together is a direct, sealed connection between the two PCs**, with the router asked to open the door, or a tiny relay anybody can run. No WebRTC: it adds megabytes and servers run by others, and a code can carry the addresses itself. | [0071](docs/adr/0071-watching-together.md) |

### spec_version 4.15.0 — 2026-12-27 (where else to watch)

Minor: one section on a title's page; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A55 | §2.1 | **A title's page says where else it can be watched**: the services showing it in this country, from TMDB with the profile's own key and named as JustWatch's list, and any page a person's own Stremio add-on names (`externalUrl`, left out until now). Each opens in the browser; the app names no service itself. | [0069](docs/adr/0069-where-else-to-watch.md) |

### spec_version 4.14.0 — 2026-12-27 (reading)

Minor: where Phase 26's catalogue comes from, and the sixth surface §15 already called for; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A52 | §3.1 | **Six surfaces, not five**: Reading is the last tab. | [0067](docs/adr/0067-what-there-is-to-read.md) |
| A53 | §14, §15 Phase 26 | **What there is to read is Wikidata's list, told by Wikipedia**, not AniList's or a chapter site's. AniList's terms forbid holding its catalogue; it is asked for the person's own list and about single works. MyAnimeList's reading list comes in as the file it exports, not by a live sync: one service that keeps both ways is enough, and AniList takes the same file. | [0067](docs/adr/0067-what-there-is-to-read.md) |
| A54 | §15 Phase 26 | **The add-on protocol gains a `chapter` kind**, asked by the work and answered with pages or a file. PDF is drawn by Windows; RAR and 7z by openly licensed Rust, because UnRAR's source may not be used in a GPL program. | [0068](docs/adr/0068-how-a-book-is-opened.md) |

### spec_version 4.13.0 — 2026-12-26 (no live service is built in)

Minor: one deliverable of Phase 25 is withdrawn, on the careful side of §2.1; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A51 | §15 Phase 25 | **Pluto TV, Samsung TV Plus and Plex are not built in, not even as choices.** Their terms were read before building: the first forbids any interface but its own, the second anything not expressly permitted, the third would not show its terms; none publishes a way in for other apps. Live Channels starts empty, and nothing is added to the allowlist. The app also chooses an HLS channel's size itself, which mpv cannot do. | [0065](docs/adr/0065-no-built-in-live-services.md), [0066](docs/adr/0066-how-live-television-plays.md) |

### spec_version 4.12.0 — 2026-12-26 (who is on screen, without a key)

Minor: where one deliverable's input comes from; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A50 | §15 Phase 23 | **The cast's photos come from Wikidata and Wikimedia Commons as well as TMDB.** With TMDB alone the feature would be missing for everyone without a key, the author included. The overlay shows the face cut from the paused frame, so no published photo is displayed; only the film's own listed cast is compared; the frame is never kept or sent. | ADR-0064 |

### spec_version 4.11.0 — 2026-12-26 (the installed size and the first frame)

Minor: two budgets in §2.3, the author's answers to P15 and P16; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A48 | §2.3 | **The installed size counts the player**: under 200 MB including libmpv (121 MB on its own), optional downloads still excluded, sizes as Windows counts them (the author: "P15 yes"). Checking it found the installer carried no libmpv at all (installed copies played through a path to the repository compiled into the exe): it now does, and `tools/bundle/check_size.py` refuses an installer without it or over the budget. Release builds use fat LTO (the exe 81.9 to 73.9 MB): installed, 186 MB. | ADR-0062 |
| A49 | §2.3 | **The local first frame is measured with the sound device awake**: a sleeping device's wake (0.6 to 1.35 s on the development machine) is waited for, so picture and sound start together rather than the picture first and the sound a second later; the wake is recorded beside the budget wherever it is measured (the author, on P16: "your call"; the default taken). | ADR-0063 |

### spec_version 4.10.0 — 2026-11-21 (disk use, and searching a person)

Minor: behaviour the author decided, question by question; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A47 | §15 Phases 5 and 7 | **The stream cache and person search.** Streaming fetches only the watched file; streamed torrents are a cache of at most 20 GB, least recently watched out first, never a download; every streamed torrent so far deleted (524 GB). A query that is a credited person's name shows their films and shows, best known first. Build output kept small by Cargo profiles and a doctor warning. | [0057](docs/adr/0057-storage-and-person-search.md) |

### spec_version 4.9.0 — 2026-11-20 (ratings, and the author's interface answers)

Minor: features the author asked for, decided by them question by question; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A46 | §15 Phase 18, Appendix F (I42) | **Ratings for any title, Continue watching removal, Surprise me in the top bar** (the author, on finding there was no way to rate a title outside the end card: "the rating system should feed into the taste profile ... it needs to work well, because on that lies the recommendation algorithm"). Half stars 0.5 to 5, no reviews; shows rated by season, the show showing the average of its rated seasons; stars and watching both count in the taste model; rated from the title page, any card's menu, the end card and a rate-a-batch screen; oxblood stars. Any title removable from Continue watching (hidden, its place kept). Surprise me a text button left of Search; I42's length choice removed. | [0056](docs/adr/0056-ratings-and-the-authors-ui-answers.md) |

### spec_version 4.8.0 — 2026-11-19 (countries and movements)

Minor: a source added for a deliverable the catalogue could not meet; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A45 | §8, §15 Phase 18 | **Countries and movements from Wikidata.** Phase 18's blind spot is "a country, a decade, a movement" and its example label is "Your blind spot: Iranian New Wave", but no title in the development catalogue has a country or a language: the IMDb datasets carry neither, and the one column for countries was written only by a TMDB path the author does not use. The hourly check now asks Wikidata (already asked at launch, ADR-0054) for each title's country of origin (P495) and film movement (P135) by IMDb id, as English names (the Soviet Union has no ISO code), in a new table (migration 0033) with every title asked recorded; what profiles met first, then every title with 1,000 votes. "Never" is said of a country or movement only once everything the profile met was asked. | [0055](docs/adr/0055-countries-and-movements-from-wikidata.md) |

### spec_version 4.7.1 — 2026-11-18 (meaning for every title without it)

Minor: a clarification of A43's scope, found by running it; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A44 | §3.3, §8, §15 Phase 17 | **Meaning for every core title without it, not only the titles a refresh added.** Run on a copy of the development catalogue, "the titles it added" were 19,052 core titles past the published meaning file, and the most voted had 4,741 votes; Wikipedia described 23 of the first 2,000. Meanwhile 1,331 core titles with 10,000 votes or more (Doctor Who, One Punch Man, Solo Leveling, Delicatessen) had no vector at all, because they had no synopsis long enough when the file was made, and A43's wording would never have reached them: a snapshot that never moves, which A43 forbids. The launch batch is now every core title the published file does not hold, most-voted first, under the same cap of 2,000 a launch; a title nobody could describe is asked again after a week if it came out in the last year, otherwise after 90 days. Tier 0 embeds at most the same 2,000 a launch. | [0054](docs/adr/0054-current-on-every-launch.md) |

### spec_version 4.7.0 — 2026-11-18 (current on every launch)

Minor: the author's requirement made explicit, with one exit criterion added to Phase 17 at their request.

| # | Section | What changed | ADR |
|---|---|---|---|
| A43 | §3.3, §8, §15 Phase 17 | **Everything the app knows is current on every launch** (the author: "THIS APP NEEDS TO BE UPDATED ALL THE TIME ON EVERY LAUNCH"). The catalogue already refreshed at launch (ADR-0030, Phase 16); what is derived from it did not: the meaning index was the published file's titles only, and the item-item matrix was ml-25m's ratings, which end in 2019. Now, after the catalogue check: new titles get a synopsis and a vector on every tier (Tier 0 included, capped at 2,000 a launch; the catalogue itself is still never embedded on Tier 0, §8); AniList's and TMDB's recommendations stand beside MovieLens in the neighbour graph, refreshed weekly; the matrix follows MovieLens' newest release; a title nobody has rated gets neighbours by meaning and people; IMDb's votes give a rising signal; rails re-rank; Settings shows each source's last update. Phase 17 gains an exit criterion: a title gained at a launch can be recommended on that launch with a truthful reason. | [0054](docs/adr/0054-current-on-every-launch.md) |

### spec_version 4.6.0 — 2026-11-17 (search by meaning in the installer)

Minor: a download replaced by a file the installer carries, at the author's request; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A42 | §2.7 | **Search by meaning ships inside the installer** (the author, round 9, after their install downloaded it and never built it: the meaning file was corrupt mid-file from a resume answered from the wrong byte, and the bad file was kept and judged by its header). The installer carries the three files, checked against the published hashes; the index builds on the machine once the catalogue is searchable; downloads that remain check where a resume starts, delete what fails, and are checked in full before use. | 0053 |

### spec_version 4.5.0 — 2026-11-17 (a title's backdrop)

Minor: an Appendix F item brought forward and widened, decided by the author; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A41 | Appendix F (I80) | **A title's page has a backdrop and its poster** (the author, round 9: empty space where the poster should be). Backdrops come from the same two sources as posters (the profile's TMDB key, or the keyless poster switch), not TMDB alone, and are built in Phase 16; cast photos stay in Phase 19. | 0052 |

### spec_version 4.4.0 — 2026-11-17 (search by meaning on a new install)

Minor: one stated exception to a consent rule, decided by the author; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A40 | §2.7 | **The meaning index is keyed by IMDb id** (found pressing Download on a copy of the author's install): the published artefact was addressed by the producer's row ids, which no install shares, so search by meaning had never worked anywhere else. A key file compiled into the app names each vector by IMDb id; nothing is republished. | 0051 |
| A39 | §2.7 | **A new install fetches search by meaning during setup** (the author, round 8: their install never had it, the offer having come after their setup and sitting below search results). Setup says so with the size; an existing install is offered it at the top of Search and in Settings. | 0050 |

### spec_version 4.3.0 — 2026-11-17 (the author's fix list)

Minor: it adds backlog items; no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A38 | Appendix F | **Eight improvements from the author's fix list** (I79–I86): where Phase 16 built the usable core of something a later phase owns (Films and TV browsing, artwork, add-on cards, season packs, the data folder), what that phase adds. The fifteen fixes themselves are in Phase 16 (`docs/design/author-brief-2026-11-17.md`). | 0049 |

### spec_version 4.2.0 — 2026-11-17 (Stremio add-ons)

Minor: it adds a capability; no exit criterion changes. A decision ADR-0040 reserves, taken by the author.

| # | Section | What changed | ADR |
|---|---|---|---|
| A37 | §2.1 | **Stremio's add-on protocol beside the app's own.** A pasted Stremio manifest (or `stremio://` link) installs like any add-on; it is asked by IMDb id; streams the player cannot open are left out; torrents it returns can be downloaded. The app still ships, suggests and names no add-on. | [0047](docs/adr/0047-stremio-addon-protocol.md) |

### spec_version 4.1.0 — 2026-11-16 (an improvement backlog)

Minor: it adds deliverables; no decision is reversed and no exit criterion changes.

| # | Section | What changed | ADR |
|---|---|---|---|
| A36 | §15 (preamble), new Appendix F | **The improvement backlog**, asked for by the author: 78 improvements to function, look and usability, each with an id (I01–I78), a size and the phase that builds it. They are deliverables of their phases, not exit criteria; at phase close each is done or carried by name. Seven are built in Phase 16 (I01, I21, I33, I38, I39, I71, I72). Three taste calls are marked ⚑ and wait for Phase 19's mockups. `tools/phasedoc` prints a phase's items in its doc. | 0046 |

### spec_version 4.0.0 — 2026-11-08 (Ready to Watch, and the phases renumbered)

Major, because every phase from 16 on changes its number. Text above this section uses the new
numbers; the entries below, and every document written before this date, use the old ones (old 16–27
are now 17–28).

| # | Section | What changed | ADR |
|---|---|---|---|
| A35 | §15 (new Phase 16; Phases 17–28 renumbered), Appendix A, Appendix E, §3, §10, §11, §12 | **Ready to Watch**, inserted before the recommendation engine after the author used the release build and found it not yet usable: the hybrid player with subtitle style, download, sync and file loading; the controller in the player and the right stick everywhere; TV shows read from their folders; a catalogue that refreshes itself daily; Home in a fixed order with the library shown at once; a first run that leaves the viewer ready to watch; `SETUP.md`; polish. 29 phases, 0–28; tiers and gates move with the numbers. | [0045](docs/adr/0045-ready-to-watch.md) |

### spec_version 3.3.0 — 2026-11-07 (release polish, reading formats, an unsigned release)

Minor: it adds deliverables and exit criteria; no decision is reversed.

| # | Section | What changed | ADR |
|---|---|---|---|
| A34 | §15 (Phases 18, 21, 25, 27) | **Release polish and reading**, chosen by the author: leaving the player shrinks the picture into its tile; shared-element motion; seamless resume and crash restore (Phase 18). Idle memory measured over the whole process tree (Phase 21). Reading gains EPUB (fixed and reflowable), DRM-free MOBI/AZW3, Guided View and a full controller scheme (Phase 25). An unsigned release with honest SmartScreen guidance, and no pre-built catalogue ever distributed (Phase 27). Windows media controls and history import were already planned and are confirmed. | [0044](docs/adr/0044-release-polish-and-reading.md) |

### spec_version 3.2.0 — 2026-11-06 (the TV keyboard, and the interface locked)

Minor: it adds deliverables, one exit criterion and a schedule; no decision is reversed.

| # | Section | What changed | ADR |
|---|---|---|---|
| A33 | §15 (preamble, Phases 11, 14, 17, 18, 19, 20) | **The TV keyboard and the remaining interface decisions**, chosen by the author question by question. The on-screen keyboard covers every text field: a Netflix-TV grid, suggestions, recent searches and word completion, Xbox-standard buttons, and a voice key using Windows speech on every tier and Whisper on Tier 2. Also: a right-side pause panel; credits then an end card when a film ends; an in-app mini player; the profile picker only with two or more profiles; Surprise me; mood shelves; an ambient idle screen; no launch intro; watch stats. **Every phase, 0–27, at full depth within about two weeks**, with no tier cut. | [0043](docs/adr/0043-tv-keyboard-and-interface-decisions.md) |

### spec_version 3.1.0 — 2026-11-06 (a TV focus language)

Minor: it adds deliverables and a scoped exception; no decision is reversed.

| # | Section | What changed | ADR |
|---|---|---|---|
| A32 | §9.0, §9.1, §9.3, §9.4, Phase 9, Phase 18 | **A TV feel**, decided by the author question by question: a white Netflix-style focus ring with an oxblood halo for keyboard and controller; Apple TV-style grow, lift, stick tilt, sheen and press; a gliding ring on a critically damped spring; TV mode with a pad (125% scale, safe margin, button hints, quiet sounds and rumble, View for full screen); and in Phase 18 a typographic billboard over the focused film's full artwork backdrop. §9.0's bans gain one exception, confined to the focus component and enforced by the design lint. The masthead stays. | [0042](docs/adr/0042-tv-focus-language.md) |

### spec_version 3.0.0 — 2026-11-05 (autonomous delivery, and a controller as a remote)

Major, because A29 reverses a standing rule: work used to wait for the author's approval.

| # | Section | What changed | ADR |
|---|---|---|---|
| A29 | §2.8, §10.2, §10.5, §10.6, §10.9, §10.10, §15, Appendix C | **Autonomous delivery**, at the author's request: Claude Code plans, decides, builds, verifies, merges and pushes without waiting, and asks only about the decisions ADR-0040 reserves (legal posture, irreversible external actions, locked technology or licence, cutting Tier B, genuine doubt about intent). Spec amendments follow the same rule. After three failed attempts it takes the recommended option instead of stopping. The understanding gate asks without blocking. Every quality rule stays, and the pre-push checks are written down, gitleaks over history included. | [0040](docs/adr/0040-autonomous-delivery.md) |
| A30 | §9.4, Phase 8, Phase 18 | **An Xbox controller drives the app like a remote**, at the author's request: the Gamepad API over the existing focus system, a ten-foot focus treatment, player mappings in Phase 8 with an exit criterion, and an on-screen keyboard plus a controller-only audit in Phase 18. | [0041](docs/adr/0041-xbox-controller-as-a-remote.md) |
| A31 | §10.5 | The merge rule now says what the project actually does — `--no-ff` merges with a summary — rather than squash-merge, which it never did. | [0040](docs/adr/0040-autonomous-delivery.md) |

### spec_version 2.0.0 — 2026-10-25 (the masthead, the overhaul, and carried criteria)

Major, because A25 reverses a stated decision: §3.1 said the destinations were "permanently in the left rail".

| # | Section | What changed | ADR |
|---|---|---|---|
| A25 | §3.1, §9.4 | **Navigation moves to a top masthead**, at the author's request: one 56px bar that is both title bar and navigation, the five destinations as words, and a **labelled Search button**. Search had been reachable only by keyboard shortcuts that appear nowhere on screen. The left rail and its collapse state are removed. Take B's type, spine numbers, 96px index column and 74vh hero all stand. | [0037](docs/adr/0037-masthead-navigation-and-final-design-overhaul.md) |
| A26 | Phase 13 | The Downloads surface is reached from the masthead's Downloads button, which shows live progress, rather than living "in the sidebar". | [0037](docs/adr/0037-masthead-navigation-and-final-design-overhaul.md) |
| A27 | Phase 18 | **A final design overhaul** is added to Phase 18, which grows from 2–3 to 4–5 sessions. It has a process: mockups before code, the artwork-free state designed as primary, no placeholder surviving, a design lint in CI, motion, and a screenshot review set the author signs off. There are four new exit criteria, and the README-screenshot criterion becomes that sign-off. The author, 2026-10-25: "the design still isn't amazing". | [0037](docs/adr/0037-masthead-navigation-and-final-design-overhaul.md) |
| A28 | Appendix B | **A built phase may close with a criterion carried to a named later phase**, keeping its measured evidence, with a destination and a reason. Raised as P14, when Phase 5's E1 (unmeasurable without Tier 0 hardware) and E3/E4 (five attempts, the last of which lowered the score) would otherwise hold the phase open indefinitely. Approved by the author. | [0036](docs/adr/0036-carry-an-unmet-criterion-to-a-named-phase.md) |

---

### spec_version 1.9.0 — 2026-09-04 (how the files are actually sorted)

| # | Section | What changed | ADR |
|---|---|---|---|
| A24 | §15 Phase 4 | **The incremental refresh cannot use `seek_past`, because IMDb's files are sorted lexicographically rather than numerically.** A21 and ADR-0030 both stated the premise "sorted by id and new titles get higher ids"; measured over the real 12,761,311-row file, numeric order first breaks at row 967,458 (`tt10001008` → `tt1000101`) and the last row is `tt9916880`, which is not the largest id. A newly issued `tt45000000` therefore lands mid-file, and seeking past our maximum walked into rows already held and died on a UNIQUE violation. The refresh now **filters by numeric id** instead. ADR-0030's decision and layers 2–4 stand unchanged; only layer 1's mechanism was wrong. Measured: 1,542 titles added, 1,086,185 ratings re-applied, **71 s**. | [0032](docs/adr/0032-imdb-ids-do-not-sort-numerically.md) |

---

### spec_version 1.8.0 — 2026-09-04 (what the sources actually publish)

| # | Section | What changed | ADR |
|---|---|---|---|
| A22 | §6.2, §11 | **No free source publishes an absolute episode number**, so Phase 4 loads the seasonal numbering and leaves `absolute_number` NULL. §11 claimed AniList provided "absolute/seasonal numbering"; it provides per-entry numbering, and an entry is one cour, so its numbers restart each season exactly where IMDb's do. §6.2 now states this and **forbids deriving the number by cumulating counts across seasons** — the arithmetic migration 0003 was written to prevent, wrong for precisely the long-running series the feature exists for. The columns and reconciliation table are unchanged: holding nothing for a number no source states is the schema working, not a gap in it. Recorded against Phase 12, where it bites. | [0031](docs/adr/0031-absolute-episode-numbering-is-not-published.md) |
| A23 | §11 | **AniList paginates only to 5,000 entries** — every request past that depth is a `400`, and `pageInfo.total` reports exactly `5000` for any query rather than warning you. The catalogue is therefore swept per `seasonYear`, id-ordered. Found by a full run failing; recorded so the next source integration checks its own depth limit first. | — |

---

### spec_version 1.7.0 — 2026-09-01 (downloads, freshness, safety)

| # | Section | What changed | ADR |
|---|---|---|---|
| A18 | §7 | **A Downloads tab is added to the feature list.** Phase 13 specified a full download manager and §7 gave it no surface — an inconsistency in this document, not a new feature. | [0029](docs/adr/0029-qbittorrent-as-optional-download-backend.md) |
| A19 | §2 (technology), Phase 13 | **A user's own qBittorrent may be used as a bulk-download backend**, over its Web API, detected and never bundled — §2's non-choice against *bundling* stands. librqbit remains required and is the **only streaming path**, because qBittorrent's sequential mode is not precise enough for the Phase 7 scheduler. This converts "rival qBittorrent on throughput" from a fight the project must win into a choice the user already has. Writing the client in Rust is also the safer option: a torrent client parses hostile input from untrusted peers. **qBittorrent is a transport only** — its search plugins, RSS feeds and tracker lists are never read, and the guard enforces it. | [0029](docs/adr/0029-qbittorrent-as-optional-download-backend.md) |
| A20 | Phase 7 | **Network interface binding**, so torrent traffic stops rather than falling back to the real connection when a VPN drops — the highest-value user-safety feature in the phase. **Seeding stops at completion by default**, because seeding is uploading and uploading is what enforcement targets. Phase 7 must also **measure against qBittorrent on both axes** and publish both numbers; losing on bulk throughput is a finding, not a failure. | [0029](docs/adr/0029-qbittorrent-as-optional-download-backend.md) |
| A21 | Phase 4, Phase 6, Phase 11 | **Catalogue freshness in four layers.** Incremental bulk refresh reusing `seek_past` (Phase 4); AniList airing schedules, which need no key (Phase 4); **search-triggered backfill** (Phase 6) — the layer that stops an outdated catalogue being a dead end, and the one nothing here covered; full re-ingest, measured at 219 s. Phase 11 must show an episode as airing **before an episode row exists**. | [0030](docs/adr/0030-catalogue-freshness.md) |

---

### spec_version 1.6.0 — 2026-09-01 (the navigation system)

| # | Section | What changed | ADR |
|---|---|---|---|
| A14 | §13.2, §11.1 | **Per-phase documents are reinstated**, with a narrower job than the ones A5 cut: `docs/phases/phase-NN-<slug>.md` is a **generated working file** — goal, deliverables, exit criteria as a live checklist, subtask log, closing evidence — not a hand-written narrative. Phase *retrospectives* still fold into the `SESSION_LOG.md` entry, so A5's actual point stands. Generation by `tools/phasedoc/generate.py` is what makes it affordable. Removing these while the session ritual still pointed at them left every session following a pointer to nothing for two phases. | [0028](docs/adr/0028-navigation-system.md) |
| A15 | §10.2 | **The session reading list is two files**: `PROJECT_STATE.json` and the current phase document. Narrows A1 further in the same direction. Six commands (`/status` `/next` `/finish` `/closephase` `/unstuck` `/decide`) encode the rituals; `docs/COMMANDS.md` is the cheat sheet. | [0028](docs/adr/0028-navigation-system.md) |
| A16 | §10.5, §12.6 | **`tools/statecheck` runs in CI and on pre-push**, failing if the repository could not be picked up by a session that knows nothing: missing or mismatched phase doc, stale `PROGRESS.md`, an unclosed phase behind the current one, a `next_action` that is a direction rather than an instruction, or **a code commit not recorded in `PROJECT_STATE.json`**. The last makes "finished work but forgot to record it" mechanically impossible. | [0028](docs/adr/0028-navigation-system.md) |
| A17 | §10 (new protocol) | **How a decision is put to the author**: the decision in one sentence, 2–3 options with honest costs, a recommendation, and **the default taken if the answer is "your call"**. Where a reasonable default exists and nothing is blocked, the default is taken and recorded rather than the session blocking on a reply. | [0028](docs/adr/0028-navigation-system.md) |

---

### spec_version 1.5.0 — 2026-09-01 (Phase 3 close)

| # | Section | What changed | ADR |
|---|---|---|---|
| A12 | §2 (technology table) | **The rationale for `sqlx` is corrected.** It was "compile-time checked queries… valuable for a learner"; the data layer does not use the `query!` macros and will not. SQLite gives them too little nullability information, so most columns would need hand-written `as "col!"` assertions — which are unchecked assertions by the author, not guarantees — and dynamic SQL cannot use them at all. The real reasons are single-file portability, WAL, and a mature async driver. A test exercising **every repository method against a freshly migrated database** is the compensating control, and is a standing requirement. | [0026](docs/adr/0026-runtime-checked-sql.md) |
| A13 | §14 | **No TMDB key ever ships.** Each user supplies their own, per profile, in settings, under their own acceptance of TMDB's terms, removable at any time. Every TMDB-dependent surface degrades to the §9.4 typographic treatment. Closes P2; the drafted enquiry to TMDB is not sent and no longer tracked. | [0027](docs/adr/0027-tmdb-per-user-key.md) |

---

### spec_version 1.4.0 — 2026-09-01 (Phase 2, design brief)

`SPEC.md` §9 rewritten to carry the author's design brief, which specifies a visual
direction the original section did not. [ADR-0023](docs/adr/0023-visual-direction.md).

| # | Section | What changed |
|---|---|---|
| A8 | **§9.0 (new)** | The direction: MUBI leads, then Spotify, Criterion, and Netflix for mechanics only. A **banned list** (purple, glassmorphism, gradients, emoji, bento grids, shadows-as-depth, Tailwind defaults, Inter as display, uniform rounding, uniform sizing) and a **required list** (depth from value and 1px lines, a real display face, wide-tracked uppercase metadata, artwork carries colour, asymmetry, idiosyncratic details). Plus **the test**: would this pass as a MUBI or Criterion screen? If it would pass as a generic dark SaaS dashboard, it has failed. |
| A9 | §9.1 | Palette revised. Greys are now **warm** (R ≥ G ≥ B) to match the warm cream ink, and the value steps are **non-linear** so elevation is rare and meaningful. Ground goes to true black behind artwork. Oxblood **stays**, with slightly raised chroma — argued in the ADR. |
| A10 | §9.2 | Display face must be a **grotesque with character**, never Inter or any neutral UI sans. Editorial serif for film titles. Small uppercase labels take **+0.12–0.16em** tracking. Scale extended to 84. |
| A11 | §9.4 | **Card sizes deliberately non-uniform**; generous vertical rhythm; `PosterCard`'s artwork-free state must be beautiful rather than a fallback. |

Carried into §9.3 from Phase 1: ADR-0020's solid opaque player panel, which this
brief treats as suiting the direction rather than as a limitation.

---

### spec_version 1.3.0 — 2026-08-31 (Phase 1, Spike A)

One amendment, from a measured platform constraint rather than a preference.

| # | Section | What changed | ADR |
|---|---|---|---|
| A7 | §9.3 | **The gradient scrim and blur-behind under player chrome are removed**, replaced by a solid opaque panel with a hard edge. Rounded corners permitted only with a matching rounded region. The **pause overlay is exempt** and keeps dim and blur. | [0020](docs/adr/0020-solid-player-chrome-region-cutouts.md) |

**Why.** Spike A established that on Windows a native child HWND always paints above
a sibling WebView2, so HTML cannot be composited over video — confirmed
independently by `ventic/ventic`, which ships the same architecture. The working
approach inverts it: cut the chrome silhouette *out* of the video window with
`SetWindowRgn` and let the page show through, which carries painting and hit-testing
both. A window region is binary, so a gradient through the hole is not expressible.

Amended deliberately rather than carrying a requirement the platform cannot meet.
[ADR-0021](docs/adr/0021-player-composition-architecture.md) records the full player
composition architecture; if wry PR #1762 (DirectComposition hosting) ever merges,
§9.3 can be restored by a superseding ADR.

---

### spec_version 1.2.0 — 2026-08-31 (Phase 0, session 0c)

Six amendments shifting the project to a **lean documentation profile**. The author
reweighted the goals: shipping the app is now the priority and the learning happens
later. Single ADR by request — [0016](docs/adr/0016-lean-documentation-and-session-profile.md).

**Governing principle: record what cannot be reconstructed, defer what can.**
Measured numbers, decisions and gotchas are recorded live because they are otherwise
gone forever. Explanatory prose can be regenerated from the code, so it is not
written now.

| # | Section(s) | What changed |
|---|---|---|
| A1 | §10.2 | Session reading reduced to `PROJECT_STATE.json`, the last `SESSION_LOG.md` entry, and §15's current-phase entry. **`SPEC.md` is no longer re-read end to end**; `CLAUDE.md` carries the standing rules. Cold resume (§10.11) keeps its fuller list. |
| A2 | §10.10 | Understanding gate fires at **tier boundaries only** — end of Phase 8, end of Phase 18, end of whatever tier the author stops at, and on request. Questions are still written every phase; they accumulate unasked. |
| A3 | §2.2 | The ~400-line rule records its explanation as **bullets in the learning note** rather than a mid-session pause. The explanation stays mandatory; the interruption does not. |
| A4 | §13.2 | Learning notes cut to four sections: what we built (3–5 bullets), why (2–3 bullets), new concepts (**a list of concept + `file:line`, no prose**), five questions. **Code tour dropped** — one traced from real code on demand beats one written from memory. |
| A5 | §11.1, §11.4, §13 | Case studies, `INTERVIEW_PREP.md` and prose expansion of `HOW_IT_WORKS.md`/`GLOSSARY.md` deferred to Phase 27 or a tier boundary; per phase only a 2–3 sentence stub and one-line terms. **Phase retrospectives fold into the `SESSION_LOG.md` entry — no separate `docs/phases/` file.** `docs/specs/*.md` stay in full, being build inputs. |
| A6 | §10.2 | Terse reporting: five-line session start, bullets not tables, no restating the spec. |

**Never deferred, and stated explicitly in §11.1:** every eval-harness metric and
performance measurement goes into **`docs/eval-results.md` the moment it is
produced** — metric, value, date, commit, command. The §10.12 regression policy
depends on those numbers and they cannot be reconstructed later.

**Explicitly not cut**, being the resume and safety mechanisms: the posture guard,
§10.8 evidence strings, §10.9 three-attempts-then-stop, per-subtask
`PROJECT_STATE.json` updates, `SESSION_LOG.md` entries, ADRs, and the eval numbers.

---

### spec_version 1.1.0 — 2026-08-30 (Phase 0, session 0a)

Seventeen amendments arising from the Phase 0 specification audit. Author approved
each ruling explicitly before any edit was made (§2.8: amend first, then build).
The seven that introduce new design carry ADRs; the ten that fix internal
contradictions or imprecision do not.

| # | Section(s) | What changed | ADR |
|---|---|---|---|
| 1 | §12.5 | Posture guard redesigned around two matchers: plaintext **structural patterns** and a **salted-SHA-256 hashed denylist**, resolving the contradiction whereby §12.5's plaintext site-name denylist violated §2.1. Documented explicitly as hygiene, not security. | [0009](docs/adr/0009-posture-guard-denylist-design.md) |
| 2 | §2.1, §12.5 | All test vectors, fixtures and documentation examples must use **RFC 2606 reserved domains**, so the guard can be proven to fire without a real forbidden string entering history. | [0009](docs/adr/0009-posture-guard-denylist-design.md) |
| 3 | §12.5 | Added the **allowlist** (`tools/guard/allowlist.txt`), which §12.5 lacked entirely despite §2.1 requiring shipped legal sources. Scoped to content/metadata source domains only; adding a line requires an ADR. | [0010](docs/adr/0010-source-allowlist-and-governance.md) |
| 4 | §2.1, §12.2 | **Fixture site-tag redaction policy**: release-group tokens kept verbatim, site tags replaced with synthetic `[SITE01]` tokens at authoring time, mapping never recorded. Resolves the collision between §12.2's "real-world filenames" and §2.1. | [0011](docs/adr/0011-fixture-site-tag-redaction.md) |
| 5 | §12.5, §12.6, §14 | Dev tooling (`guard`, `doctor`) fixed as **Python 3.12, stdlib only, permanently**; hooks activated via **`core.hooksPath`**; gitleaks **pinned in CI** with a regex fallback locally. All three were unspecified. Python added to §14. | [0012](docs/adr/0012-dev-tooling-language-and-hooks.md) |
| 6 | §14, Phase 4, Phase 14 | **TMDB is now optional, not required.** The app is fully functional on the offline IMDb + MovieLens catalogue with no key. Resolves the contradiction between §14 and the §3.3 two-minute onboarding promise. Cold-start taste defaults to the three artwork-free methods; the poster grid appears only once artwork exists. | [0013](docs/adr/0013-tmdb-optional-offline-first-catalogue.md) |
| 7 | §2.7, Phase 4 | Embedding artefacts ship as **versioned GitHub Release assets**, explicitly permitted by an amended §2.7 and requiring consent with size shown. Added the Phase 4 subtask that **produces** the artefact — previously unowned work. | [0014](docs/adr/0014-embedding-artefact-distribution.md) |
| 8 | §8, Phase 1, Phase 5 | **Tier 0 embeds queries but never documents.** Resolves the three-way disagreement between §8, Phase 5 and R3. Spike C must measure query latency specifically; >~30 ms p95 escalates under §10.9 rather than widening the budget. | [0015](docs/adr/0015-tier-0-query-embedding.md) |
| 9 | Appendix D (R3) | R3 impact raised **Moderate → Moderate/Severe**, since ONNX Runtime is now required on all tiers. Spike C gates Phase 5. | — |
| 10 | Phase 0 | Exit criterion "CI passes on `main`" was circular against §10.5's branch-per-phase rule. Now: green on `phase/00-bootstrap`, **and** on `main` after merge. | — |
| 11 | Phase 21 | Dependency changed from "18, 20" to **"18 (20 optional)"**. Tier B contained Phase 21 but not Phase 20, making Tier B — the designated definition of done — unreachable as specified. | — |
| 12 | Appendix A | Dependency graph **regenerated from the phase headers**, which are now stated to be authoritative. Corrected phantom `2 → 8` edge, disconnected Phase 14 root, and missing edges for 21, 22, 23, 25, 26. | — |
| 13 | §7 | Repository layout was missing `tools/guard/`, `tools/doctor/`, `.githooks/`, `spikes/`, `docs/RISKS.md`, `docs/DECISIONS_PENDING.md`, `docs/PERFORMANCE.md` and `docs/MANUAL_TESTS.md`, all of which Phase 0 or Phase 1 requires. Added. | — |
| 14 | §2.3, Phase 1 | Budgets **labelled by tier**. §2.3 is Tier 0 and governs; Phase 1's <2 s and <200 MB are Tier 2 dev-machine targets. Neither number changed. Search budget now explicitly includes query embedding. | — |
| 15 | Phase 3 | Exit criterion split so the **100 ms applies unambiguously to indexed lookup**, not to bulk insertion of 500,000 rows. | — |
| 16 | Phase 16, §12.2 | "Beats a popularity baseline by > 40%" clarified as **relative** (a ratio), not percentage points. | — |
| 17 | Phase 11, Phase 24 | **Rotten Tomatoes cut** (no free API; scraping violates its terms) — use IMDb, TMDB, AniList. Phase 24's FAST services go on the allowlist with justification; **`iptv-org` is not bundled** and becomes a user-pasted URL. | — |

Deferred rather than resolved, and tracked in `docs/DECISIONS_PENDING.md`: the
GPL-3.0 "source only, no compiled installers" posture versus Phase 27's packaging
deliverables and the §2.3 installed-size budget.
