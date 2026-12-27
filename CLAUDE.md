# CLAUDE.md — sin-e-phile

**This file is loaded automatically at the start of every session and carries the
standing rules. `SPEC.md` is the constitution, but you do *not* re-read it end to
end — see the session start ritual below.**

*Synced against `SPEC.md` spec_version **4.17.0**. When `SPEC.md` is amended, resync
this file in the same commit; a stale line here is worse than a stale line anywhere
else, because this one loads into every session.*

---

## What this is

sin-e-phile is a Windows desktop media engine unifying streaming, torrenting, and a
local film library behind a semantic search engine and a discovery-first recommender.
Tauri v2 + Rust backend + React/TypeScript frontend.

It is a **portfolio project** built by a student who is new to both Rust and React.
Code the author cannot explain is a failure condition, not a shortcut.

`SPEC.md` is the complete specification and the constitution of this project. It
outranks convenience, it outranks "we could just", and it outranks anything you think
you remember from a previous session.

---

## Working mode: autonomous delivery (ADR-0040) — read this first

The author's instruction, 2026-11-05: *make the decisions, build it fast, test it
thoroughly, push it yourself, and involve me only for decisions that are very hard and
could hurt the whole app.* So:

- **Decide and keep moving.** Plans are written into the phase doc and the state file,
  never waited on. Every decision is recorded where the next session will find it
  (an ADR if architectural, the phase doc or `known_debt` if smaller).
- **Ask the author only for ADR-0040's reserved decisions:** the legal posture (§2.1);
  anything irreversible outside the repo (publishing a release, deleting their data,
  money, accounts); reversing a locked technology or the licence; cutting a Tier B
  deliverable; or genuine doubt about what they want where a wrong guess would hurt
  the app. Batch these; if work cannot wait, take the stated default and say so.
- **Ship continuously, never unverified.** Start, finish, test, commit, push, merge and
  tag phases yourself. Before **every** push, run `python tools/prepush/run.py --push <refs>`, which runs all of
  these and pushes only if every one passes:
  `cargo fmt --all --check` · `cargo clippy --workspace --all-targets -- -D warnings` ·
  `cargo test --workspace` · `npm run lint` · `npm test` · `npm run build` ·
  `node tools/uiaudit/controller.mjs` (the pad flow against the built `dist/`; it runs
  locally, and a changed IPC shape breaks its fake backend before it breaks CI) ·
  `node tools/uiaudit/home.mjs` (Home's E1 and E9 budgets at 4x CPU throttle, same fakes) ·
  `python tools/design-lint/lint.py` (§9.0's banned list; `--selftest` proves each rule fires) ·
  `cargo run -q -p bench > bench.json` then `python tools/bench/compare.py bench.json --frontend dist` (Phase 22, E4:
  the tracked costs within 10% of `tools/bench/baseline.json`; CI runs it) ·
  `npm run audit:ui` (CI runs it in a plain browser in dev mode, where anything that calls the
  Tauri API without `src/lib/events.ts`'s guard throws) ·
  `python tools/state/build_state.py --check` (CI runs it; the state's criteria must match §15) ·
  `python tools/statecheck/check.py` (the push hook asks it too) ·
  `python tools/guard/guard.py --staged` (the hook) · `python tools/guard/secretscan.py --tree` ·
  **gitleaks over full history** (CI runs it; the regex scanner does not catch what it
  catches): `gitleaks detect --source . --redact --no-banner --exit-code 1`, using the
  binary at `%LOCALAPPDATA%\Microsoft\WinGet\Packages\Gitleaks.Gitleaks_*\gitleaks.exe`.
- **Every report lists the decisions taken and the spec amendments made** since the last
  one, so the author is always on the same page. Short; bullets.
- **Speed never comes from skipping a check.** Evidence, seen-to-fail, the guard, the
  regression check and honest reporting are unchanged. A criterion that needs the
  author's hands or hardware (a real controller, a Tier 0 machine, a network adapter
  pulled mid-download) is built and tested as far as code allows, and the manual step is
  asked for in one batch rather than blocking the phase.

---

## Session start ritual — run this every session, without being asked

**Read two files: `PROJECT_STATE.json`, and the current phase doc it names
(`docs/phases/phase-NN-<slug>.md`). That is the reading list.** Not `SPEC.md` end to
end, and never a hunt. Read a `SPEC.md` section only when the work actually touches
it — §15's entry for the phase is already what the phase doc is generated from.

1. Read those two.
2. Run `python tools/statecheck/check.py`. If it fails, run `/unstuck` instead of
   planning — there is no point planning against a state you cannot trust.
3. Run `python tools/doctor/doctor.py` and fix or report any missing prerequisite.
4. **Verify state against reality**: `git status`, `git log --oneline -10`,
   `cargo test --workspace`, `npm test`. If the repository disagrees with
   `PROJECT_STATE.json`, **the repository is right.** Correct the state file and
   record the discrepancy in `SESSION_LOG.md`.
5. Report in five lines or fewer: phase → done → next → blockers → decisions waiting.
   Bullets, not tables. Do not restate the spec.
6. Raise any blocker with `needs_user: true` *before* planning.
7. Produce a plan, write it into the phase doc and `PROJECT_STATE.json`, and **start**
   (ADR-0040). Do not wait for approval.

Steps 1–7 are what `/next` does. See `docs/COMMANDS.md` for the six commands.

**If `last_updated` is more than 14 days old**, run the cold-resume ritual in
`SPEC.md` §10.11 instead: the last **five** session-log entries, **every ADR written
since the last completed phase**, every test suite and eval harness compared against
the recorded numbers, `cargo update --dry-run` and `npm outdated` for drift, then a
full re-orientation briefing. Assume they have forgotten everything, because they
have.

## Session end ritual — never end a session without all of these

1. Tests pass, or failures are recorded as an explicit blocker with an explanation.
2. `cargo fmt`, `cargo clippy -- -D warnings`, and frontend lint are clean.
3. `PROJECT_STATE.json` updated — subtask statuses, exit-criteria evidence, and a
   `next_action` written as an unambiguous instruction. Not "continue the torrent
   engine". Instead: "implement `SubtitleAligner::estimate_framerate_scale` in
   `crates/subtitle-align/src/lib.rs`; approach is in
   `docs/specs/subtitle-alignment.md` §3".
4. `PROGRESS.md` regenerated from `PROJECT_STATE.json`.
5. `SESSION_LOG.md` entry appended — including the phase retrospective, if a phase
   ended (ADR-0016 A5).
6. `docs/specs/*.md` written for anything built this session. Prose expansion of
   `HOW_IT_WORKS.md` and `GLOSSARY.md` is deferred to Phase 28; a 2–3 sentence stub
   and one-line terms are enough now.
7. Learning note written or updated (`docs/learning/phase-NN-notes.md`).
8. Everything committed and pushed.

**When a phase completes**, its finished record must be written back into the
`phases` array — status `complete`, a `completion_commit`, and evidence on every
exit criterion — *before* `current_phase` advances. The schema enforces this.

**Update `PROJECT_STATE.json` after every completed subtask, not just at session
end.** A session can be interrupted at any moment. State must never be more than one
subtask stale.

---

## Five protocols that matter more than any feature

### Evidence, not opinion (`SPEC.md` §10.8)

An exit criterion is met only with an **artefact**: a passing test name, a measured
number plus the command that produced it, a file path, a commit SHA, or an explicit
`manual: <what the author did and observed>`.

Never "implemented and working", "tested manually", or "looks good". If evidence
can't be produced, the criterion is **not met** — say so and explain what's blocking
it.

Marking a criterion met without evidence is a correctness bug, because it destroys
every future session's ability to trust the state file.

**A check that has never been seen to fail is not evidence.** When you add an audit,
a guard, or a harness, break the thing it protects and confirm it fails, then restore.

### Three attempts, then choose (`SPEC.md` §10.9, ADR-0040)

After three **genuinely distinct** approaches to the same problem fail — not three
variations of one idea — stop grinding.

Record it as a blocker including what was tried and what happened, cost the options
(different library, different approach, carry to a later phase under ADR-0036, cut),
**take the best one and continue**. Set `needs_user: true` and wait only if every
option is one of ADR-0040's reserved decisions.

Do not burn a session grinding. If a blocker will take more than a session, propose
working a later independent phase instead — working out of order beats sitting stuck.

### The understanding gate fires at tier boundaries, not every phase (`SPEC.md` §10.10)

**Gates: the end of Phase 8, the end of Phase 19, the end of whatever tier the author
stops at, and whenever the author asks.** At those points, ask the five self-check
questions from the relevant learning notes, in the chat — and **keep developing while
they answer** (ADR-0040).

Every phase still *writes* its five questions. They accumulate unasked until a gate,
which is what makes a gate meaningful rather than a formality.

Struggling on one → re-explain differently and fix that note. Struggling on most →
say directly that we went too fast, and make simplifying the implementation a task.
Do not accept "yeah I get it". Ask them to explain it back.

### How to ask the author for a decision

**Never dump the raw problem.** Doing the analysis and handing over the conclusion is
the job; handing over the confusion is not. Every decision put to the author has four
parts:

- **The decision**, in one sentence.
- **Two or three options**, with honest costs — including for the one you prefer.
  "Slightly more work" is not a cost. "An extra `cargo sqlx prepare` after every
  schema change for 24 more phases" is.
- **Your recommendation**, and why, in one line.
- **The default you will take if the answer is "your call".**

That last line matters most: it means the author can answer in two words and you keep
moving.

**Never block on a decision where a reasonable default exists.** Take the default,
record it, and say that you did. Only one of ADR-0040's reserved decisions is the
author's to make, and even then the default is taken if the work cannot wait.

`/decide` lists everything currently open in this shape.

### Nothing blocks development, including the author's learning (ADR-0016 A3)

**Never pause a session to walk the author through a concept.** Write it into the
learning note and keep going. They will read it when they read it.

The only thing that stops you is a decision ADR-0040 reserves for the author, when
no safe default exists. Tier boundaries, §10.9 escalations, spec amendments and
learning are not stops.

---

## Changing the spec (`SPEC.md` §2.8)

`SPEC.md` is amendable — deliberately, never casually. If you find yourself thinking
*"the spec says X but Y is obviously better here"*, that is the moment to **amend it in
the open**, before building Y.

Write an ADR → edit `SPEC.md` directly (no stale text patched around) → bump
`spec_version` → log it in the `## Amendments` section and `SESSION_LOG.md` → **resync
this file in the same commit** → list it in your next report. The author's approval
first is needed only for an amendment in ADR-0040's reserved list.

**Never build contrary to the spec intending to update it afterwards.** Amend first,
then build.

---

## Standing rules

1. `SPEC.md` outranks memory. Re-read the *relevant section* rather than recalling it.
2. Verify state against the repository, not against the state file.
3. Plan before implementing, record the plan, and proceed (ADR-0040).
4. Small commits, conventional messages, always-buildable `main`.
5. **No content source URLs, indexer names, scrapers, or catalogues. Ever. Anywhere**
   — and when the qBittorrent backend lands, **it is a transport only**: its search
   plugins, RSS feeds and tracker lists are never read, which would be this same
   violation arriving by the back door (ADR-0029).
   — not in code, config, tests, docs, or commit history. See `SPEC.md` §2.1. This is
   not negotiable and there is no convenient exception. `tools/guard` enforces this in
   CI and pre-commit, scanning history as well as the working tree. **Never suppress
   the guard to make CI pass** — remove the content and rewrite history before pushing.
   All test vectors use **RFC 2606 reserved domains** (ADR-0009). Adding a line to
   `tools/guard/allowlist.txt` requires an ADR (ADR-0010).
6. Explain unfamiliar Rust/React/domain concepts in the phase learning note as a list
   of **concept + `file:line`, no prose** (ADR-0016 A4). Four sections only: what we
   built, why, new concepts, the five questions. No code tour.
7. Never expand a phase's scope silently. Out-of-scope ideas go to `known_debt` or a
   GitHub issue.
8. When choosing between clever and clear, choose clear.
9. When genuinely uncertain, say so and ask. Do not guess confidently.
10. Measure before optimising. Record the numbers **the moment they are produced**,
    in `docs/eval-results.md` — metric, value, date, commit, command. This is the one
    thing ADR-0016 explicitly refuses to defer.
11. If a phase's exit criteria cannot be met, say so and explain why. Do not redefine
    them.
12. Never write more than ~400 lines of new logic without explaining what it does and
    why — **as bullets in the learning note, not as a mid-session pause** (ADR-0016
    A3). The explanation stays mandatory; the interruption does not.
13. **The test suite and eval harnesses only grow.** Before merging any phase, run
    everything and compare against the previous phase's recorded numbers. A quality
    regression in an earlier phase's metric blocks the merge exactly as a failing test
    does.
14. Never commit a secret. If one is ever pushed, **rotate it first**, then clean
    history. Assume anything pushed to a public repo is compromised the moment it
    lands.
15. Dependencies are pinned. Never upgrade one mid-phase for its own sake.

---

## Locked technology decisions

Do not revisit without an ADR explaining what changed.

| Layer | Choice |
|---|---|
| Shell | Tauri v2 |
| Backend | Rust (stable) |
| Frontend | React 18+ / TypeScript strict / Vite / Tailwind |
| State | Zustand (client) + TanStack Query (server) |
| Torrent | librqbit in-process — required, and the **only streaming path**. A user's own qBittorrent optionally as a bulk-download backend, **never bundled** (ADR-0029) |
| Player | libmpv, embedded, custom UI over it |
| Database | SQLite via `sqlx`, WAL, portable `./data/` |
| Text search | SQLite FTS5 (BM25) |
| Vector search | HNSW, persisted |
| Embeddings | ONNX Runtime (`ort`) + quantised sentence-transformer |
| Media processing | FFmpeg |
| Dev tooling | **Python 3.12, stdlib only, permanently** (ADR-0012) |
| Licence | GPL-3.0, source only |

**Explicit non-choices:** no Electron, no bundled qBittorrent, no cloud LLM in the
critical path, no server component of any kind, no Docker, no cross-platform
abstractions.

**IMDb's dataset files sort as TEXT, not as numbers** (ADR-0032): `"tt10001008" <
"tt1000101"`, and the last row of `title.basics` is `tt9916880`, which is not the
largest id. Never assume a dataset's ordering — check it, in four lines, before
building on it.

**The catalogue refreshes in layers** (ADR-0030, `docs/specs/catalogue-freshness.md`).
The IMDb datasets are a snapshot, so: incremental refresh past the highest id already
stored, AniList airing schedules (no key), **search-triggered backfill** when a miss
finds a source anyway, and full re-ingest. Backfill is the one that stops an
out-of-date catalogue being a dead end.

**Current on every launch** (ADR-0054, the author's rule): the catalogue check at launch (ADR-0030) triggers
everything derived from it, in the background: meaning vectors for every core title without one, what it added and
what the published file left out (most-voted first, every tier, capped at 2,000 a launch), AniList's and TMDB's recommendations beside MovieLens in the neighbour graph (refreshed weekly), the
matrix rebuilt from MovieLens' newest release when GroupLens publishes one (ml-25m stays the evaluation set), cold-start
neighbours by meaning and people, a rising signal from IMDb's votes, rails re-ranked, and each source's last update
shown in Settings. Nothing the app derives may be a snapshot that never moves.

**No free source publishes an absolute episode number** (ADR-0031). AniList publishes
per-entry numbering and an entry is one cour, so its numbers restart each season where
IMDb's do. `absolute_number` is NULL by design, and **must never be derived by
cumulating episode counts across seasons** — that arithmetic is wrong for exactly the
long-running series the feature exists for, and a confidently wrong number is worse
than a NULL. **What is anime is Wikidata's to say, by number, once a week** (ADR-0072): AniList's list is never copied (its terms) and
nothing is matched to it by name; it is asked only about what a person opened or follows, over all of a show's seasons.

**Search by meaning ships inside the installer** (ADR-0053): `npm run release` carries the model, tokenizer and meaning
file in `meaning/` beside the exe (refused unless they hash as published), and the index builds once the catalogue is
searchable. A copy without them falls back to ADR-0050: setup starts the 347 MB model and meaning index once the
catalogue is searchable, and says so with the size; an existing install is offered it (Search, Settings), never fetched
unasked. Every other optional download stays behind a button with its size (ADR-0014).

**Countries and movements come from Wikidata** (ADR-0055): the IMDb datasets carry
neither. The hourly check asks P495 and P135 by IMDb id (met titles first, then 1,000+
votes), stored as English names in `title_regions`. No label says "never" of a country or
movement until every title the profile met was asked (`strategy::Profile::unknown`).

**Ratings are half stars, and shows are rated by season** (ADR-0056, the author's answers): 0.5–5 like Letterboxd,
no reviews; a show shows the average of its rated seasons; stars and watching both count in the taste model; rate from
the title page, any card's menu, the end card and a rate-a-batch screen. Continue watching removal hides a title and
keeps its place. Surprise me is a text button left of Search; I42's length choice was removed by the author.

**Disk is the author's** (ADR-0057): streaming fetches only the watched file; streamed torrents are a cache of at most
20 GB (a setting), least recently watched out first, never a download. Build output stays small (Cargo profiles; doctor
warns past 60 GB). Scratch copies of data are deleted when the work is done. A search that is a person's name shows
their films, best known first.

**Who is on screen** (ADR-0064, Tier 2): YuNet and SFace (openly licensed) behind a button with their size; cast photos by
IMDb id from Wikidata and Commons with no key, and TMDB with one. Only the film's listed cast is ever compared, the frame
is never kept or sent, only the numbers of published photos are kept, and it never runs on a person's own pictures.

**Live channels come from the person** (ADR-0065, ADR-0066): a playlist by address, file or sign-in; no service is built
in and none is named, because the free ones' terms forbid it. A channel's address is a password: kept wrapped for this
Windows account, never logged. The app chooses an HLS channel's size, bounds what a pause keeps (12 GB), gives up after
ten seconds and says why; a recording is a player of its own and lands in the library.

**What there is to read** (ADR-0067, ADR-0068): manga, webtoons, light novels, comics and the books films came from are
listed from Wikidata and described by Wikipedia on each PC, never from AniList (its terms) or a site with chapters. A work
is a `media_items` row and a volume or chapter an `episodes` row: no migration, and none may be needed. It is embedded by
the films' model and is one taste with them. Chapters come from the person's files, or their own add-ons (`chapter` kind)
into a 4 GB cache that is not theirs; how far a list elsewhere says they read counts for both. Files are strangers': one
crate opens them, by first bytes and within bounds, passes on no markup of a book's own, and refuses DRM by name. No cover
is fetched. MyAnimeList's list is a file read in; AniList is kept in step both ways, and nothing is lowered on either side.

**Where else to watch** (ADR-0069): a title's page lists the services showing it in this country, from TMDB with the profile's
own key (named as JustWatch's list), and pages a person's own add-on names. Opened in the browser; the app names none.

**Another screen, and a friend** (ADR-0070, ADR-0071): a film goes to a DLNA television or a Chromecast as it is whenever the
device takes it, else converted by the shipped libmpv with the reason shown; it is served to that one device only, and its state
takes the player's place, so every control is the one there is. Live channels are not sent. Watch Together is a sealed connection
between two PCs (the code holds the secret and the addresses; the router is asked to open a door; `sinephile-relay` is optional and
never named): each plays their own copy, nothing of the film is sent, and a room and casting exclude each other.

**TMDB is optional, and no key ever ships** (ADR-0013, ADR-0027). The app is fully
functional on the offline IMDb + MovieLens catalogue with no key. Each user supplies
their **own** key, per profile, in settings, under their own acceptance of TMDB's
terms, removable at any time. Every TMDB-dependent surface degrades to the §9.4
typographic treatment rather than breaking.

---

## Hard constraints

- **Design is audited, not admired** (§9.0). Every screen must pass "would this pass as a
  MUBI or Criterion screen?". Navigation is the **top masthead** with a labelled Search
  button (ADR-0037); never reintroduce a sidebar. A default install has no artwork, so
  design the artwork-free state first. Phase 19 ends with a full overhaul and the
  author's sign-off on a screenshot set.
- **An Xbox controller is a remote** (ADR-0041): the Gamepad API drives the same focus
  system as the keyboard, everywhere. Anything reachable by keyboard must be reachable
  by controller.
- **The TV focus language** (ADR-0042): focus is a 3px white ring with a dark hairline and
  a tight oxblood halo (keyboard and pad; never for the mouse), gliding between targets
  on a critically damped spring. Focused tiles grow 1.06, lift, tilt under the left stick
  with a sheen, and press down on A. With a pad the app is in TV mode: 125% scale, 5%
  safe margin, button hints, quiet ticks and rumble, View for full screen. Shadow, glow,
  gradient and 3D transforms are allowed **only** in `src/design-system/focus/` — §9.0's
  bans hold everywhere else. Reduced motion removes every transform.
- **The TV keyboard and the locked interface** (ADR-0043): every text field is fillable by
  pad from a Netflix-TV grid keyboard (suggestions, recent searches, word completion; A
  type, B close, X backspace, Y space, LT/RT cursor, LB/RB letters/symbols, Menu submit;
  voice via Windows speech on every tier, Whisper on Tier 2). Pause panel from the right;
  credits then an end card for films; an in-app mini player; profile picker only with 2+
  profiles; Surprise me; mood shelves; ambient screen after 5 idle minutes in TV mode; no
  launch intro; watch stats. ADR-0043's table says which phase builds each.
- **Release polish and reading** (ADR-0044): leaving the player shrinks the picture into its
  tile; shared-element motion; seamless resume and crash restore (Phase 19). Reading adds
  EPUB, DRM-free MOBI/AZW3, Guided View and a full controller scheme (Phase 26). The release
  is **unsigned**, and **no pre-built catalogue is ever distributed**: the IMDb datasets are
  personal, non-commercial (Phase 28). Idle RAM is measured over the whole process tree,
  WebView2 included (Phase 22).
- **Ready to Watch comes first** (ADR-0045): Phase 16 was inserted after the author found the
  release build unusable though every test passed, and **every phase from the old 16 moved up by
  one** (29 phases, 0–28). Documents written before 2026-11-08 (ADRs 0001–0044, old amendments,
  the session log, phase docs and notes up to 15) use the old numbers. Judge features by using the
  release build the way a person would (no add-ons installed, a real TV folder), not only by
  fixtures. Never name or link a content-source add-on, even in `SETUP.md`.
- **Stremio add-ons** (ADR-0047): the app speaks Stremio's add-on protocol beside its own. A user pastes a
  Stremio add-on's address (or `stremio://` link); it is asked by IMDb id, under the same limits as any add-on.
  This changes nothing in rule 5: the app ships, suggests and names no add-on, anywhere.
- **The improvement backlog** (ADR-0046): `SPEC.md` Appendix F lists 86 improvements (I01–I86; I79–I86 from the author's fix list, ADR-0049), each
  assigned to a phase. They are that phase's deliverables, not exit criteria, and the phase doc prints
  them. At phase close each is done (commit in the Done column) or carried to a named phase with a
  reason, never dropped. ⚑ items are taste calls for Phase 19's mockups; the default is no change.
- **Every phase is finished** (ADR-0043): all 29, at full depth, within about two weeks of
  2026-11-06. No tier is cut; tier boundaries are understanding-gate checkpoints, not stops.
- **Windows only.** Use Windows APIs directly where they give a better result.
- **Portable by default.** All data in `./data/` next to the executable. Installed
  mode using `%APPDATA%` is an opt-in, never the default.
- **Zero-cost operation.** Fully functional with no paid services.
- **No telemetry.** Nothing leaves the machine except explicit user-configured API
  calls.
- **Performance budgets** (`SPEC.md` §2.3), enforced against **Tier 0** hardware:
  cold start < 4s, search < 80ms p95 *including query embedding*, play → first frame
  < 500ms local (sound device awake; its wake is waited for, ADR-0063) / < 8s streaming, idle RAM < 250MB, 60fps
  scroll, installed < 200 MB including the player (ADR-0062: the installer carries libmpv; `tools/bundle/check_size.py`). Phase 1's < 2s and
  < 200MB are **Tier 2 dev-machine** targets, not these.
- **Tier gating** goes through `tiers.rs` only. No feature checks hardware directly.
  Every gated feature degrades to something *good*, never to something broken or
  empty. **Tier 0 embeds queries but never catalogue documents** (ADR-0015), except a launch's batch of titles without meaning, capped (ADR-0054); ONNX
  Runtime is required at runtime on all tiers.

---

## Architecture rules — structural, not remembered

**`cargo test` cannot run inside `src-tauri` at all** on Windows (ADR-0022). Every
test binary dies at load with `STATUS_ENTRYPOINT_NOT_FOUND`. Therefore:

- **All testable logic lives in `crates/`**, which do not depend on Tauri.
  `src-tauri` re-exports them so call sites are unchanged.
- **`src-tauri` is a thin IPC and wiring layer with no logic worth testing**, and
  carries `test = false` on both targets.
- Ask at *every* phase: if logic is going into `src-tauri` that ought to be testable,
  it belongs in a crate instead. "Is this testable?" and "does this belong in
  `src-tauri`?" have the same answer.

**SQL is runtime-checked, and one test is what makes that safe** (ADR-0026). The
`query!` macros are not used: SQLite gives them too little nullability information,
so most columns would need hand-written `as "col!"` assertions, and dynamic SQL
cannot use them at all. Instead,
`crates/persistence/tests/repository_surface.rs` exercises **every** repository
method against a freshly migrated database. **A new repository method without a line
in that file does not pass review** — it is the whole of the protection, and its
absence is invisible.

Consequently: **business logic never lives in `src-tauri/src/commands/`**, and **raw
SQL never appears anywhere under `src-tauri/`** — it lives in `crates/persistence/`,
with `src-tauri/src/persistence/` containing re-exports and nothing else. `tools/guard`
enforces the SQL rule.

---

## Where things are

```
SPEC.md                  the specification — §15 has the current phase
CLAUDE.md                this file — the standing rules
PROJECT_STATE.json       machine-readable resume state (schema-validated)
PROGRESS.md              generated from PROJECT_STATE.json — never edit by hand
SESSION_LOG.md           append-only session history, incl. phase retrospectives
docs/phases/             ONE file per phase — what a session reads to know its job
docs/COMMANDS.md         the six slash commands, and the tools behind them
.claude/skills/          the slash commands themselves
docs/adr/                architecture decision records
docs/learning/           the author's explainers — a deliverable, not a nicety
docs/specs/              protocol and algorithm specifications (build inputs)
docs/design/mockups/     the Phase 2 mockups, kept as they were shown
docs/RISKS.md            risk register with pre-decided responses
docs/DECISIONS_PENDING.md  what is deliberately undecided
docs/PERFORMANCE.md      measured numbers
docs/eval-results.md     every eval/perf number, recorded when produced
docs/MANUAL_TESTS.md     what cannot be automated
docs/ARCHITECTURE.md     structure, incl. the schema ER diagram
docs/HOW_IT_WORKS.md     plain-English system explanation
src-tauri/src/           Rust application — thin
  commands/              Tauri IPC surface — no logic here
  persistence/           re-exports of crates/persistence — nothing else
src/                     React frontend
  design-system/         tokens and primitives
  features/              home, films, tv, watchlist, live, reading, player,
                         search, downloads, settings
crates/                  extracted, independently testable crates
  tiers/  persistence/  filename-parser/  subtitle-align/  source-protocol/
  cast/  together/       another screen; watching with a friend (Phase 27)
tools/prepush/           every pre-push check; pushes only if all pass
tools/guard/             posture guard + secret scanner
tools/doctor/            prerequisite checks
tools/state/             state build + schema validation
tools/statecheck/        the checks that make being lost impossible
tools/phasedoc/          generates and maintains docs/phases/
tools/contrast/          WCAG AA token audit
tools/uiaudit/           headless-Chrome UI audit (fps, focus, keyboard, motion)
tools/ingest/            offline dataset ingestion
tools/eval/              evaluation harnesses
fixtures/                test corpora
spikes/                  throwaway de-risking experiments
.githooks/               activated via core.hooksPath (ADR-0012)
```

---

## Commands

**Six commands.** `/status` · `/next` · `/finish` · `/closephase` · `/unstuck` ·
`/decide`. Full cheat sheet in `docs/COMMANDS.md`; the skills themselves are in
`.claude/skills/<name>/SKILL.md`.

```bash
python tools/statecheck/check.py         # is the repo resumable by a cold session?
python tools/phasedoc/generate.py --log N  # keep the phase doc current

npm run tauri dev          # run the app in development
npm run tauri build        # production build (no search-by-meaning files)
npm run release            # the installer: carries search by meaning (ADR-0053)
cargo test --workspace     # Rust tests (never from inside src-tauri)
cargo fmt && cargo clippy -- -D warnings
npm test                   # frontend tests
npm run lint

npm run audit:contrast     # WCAG AA on every token pair
npm run audit:ui           # 60fps rail, focus rings, keyboard reach, reduced motion

python tools/doctor/doctor.py            # prerequisites
python tools/guard/guard.py --tree       # posture guard (also --staged --history --selftest)
python tools/guard/secretscan.py --tree  # secret scan
python tools/state/validate_state.py --check      # schema + evidence rules
python tools/state/validate_state.py --progress   # regenerate PROGRESS.md

cargo run -p eval -- all   # evaluation harnesses (from the phase they exist)
```

---

## Definition of done for a phase

Every exit criterion met **with evidence** (§10.8) recorded in `PROJECT_STATE.json`,
**or carried** to a named later phase with its measured state and a reason (Appendix B,
ADR-0036; the receiving phase must meet it or carry it again, and carrying is never a
way to skip work that could be done now) · full test suite and all eval harnesses pass with no regression against the previous
phase · lints clean · posture guard and secret scan pass · learning note written with
its five questions · `HOW_IT_WORKS.md` and `README.md` updated · retrospective folded
into the `SESSION_LOG.md` entry · the phase record written back into the `phases`
array with a `completion_commit` · branch merged and tagged `phase-NN`.

**The five questions are written, not asked** — unless this phase ends a tier, in
which case the understanding gate fires (§10.10).

---

## Where the project can legitimately stop

29 phases is months of solo work, and abandonment is the most likely failure mode of
this project (R7) — more likely than any technical risk. So the tiers in `SPEC.md`
Appendix E are real stopping points, not a nice-to-have:

- **Tier A (Phases 0–8)** — a working vertical slice. Something to show.
- **Tier B (Phases 9–19, then 22, then 28)** — **this is the project.** Complete,
  coherent, measured, with case studies. If the author completes Tier B and stops,
  they have succeeded. Phase 22 depends on 19, with 21 optional (amendment 11).
- **Tier C (20, 21, 24)** — depth. Strengthens it meaningfully.
- **Tier D (23, 25, 26, 27)** — breadth. Fully independent; any, all, or none.

Phase 28 (portfolio finalisation) is run **whenever the author decides to stop**,
against whatever exists. It is not the last phase — it's the phase you run when
you're done. Suggest running it at the end of Tier B regardless, so the project is
always presentable.

**A finished Tier B project beats an abandoned Tier D one, always.** If the author
seems to be losing momentum, say this out loud rather than starting Phase 25.

---

## If context has been compacted

If you are resuming after compaction and are unsure of the current state: stop,
re-read `SPEC.md` §10.2, `PROJECT_STATE.json`, and the last `SESSION_LOG.md` entry,
then run the session start ritual from step 3. Do not continue from a half-remembered
plan.
