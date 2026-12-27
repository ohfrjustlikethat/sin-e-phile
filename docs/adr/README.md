# Architecture Decision Records

Every non-obvious decision in this project gets a record here, written **at the
moment of deciding** (`SPEC.md` §11.2). An ADR is required for: choosing between
libraries, designing a public interface, choosing an algorithm where alternatives
exist, any performance trade-off, and any deviation from `SPEC.md`.

Format: Context / Decision / Consequences / Alternatives Considered. See
[0001](0001-record-architecture-decisions.md).

**Terse from ADR-0016 onward** — bullets, roughly 15 lines. ADRs are mandatory and
are not what gets cut; length is. The Alternatives section is the one that must
never be empty: if nothing was genuinely rejected, there was no decision.

## Index

| # | Title | Status | Date |
|---|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | Accepted | 2026-08-30 |
| [0002](0002-tauri-v2-over-electron.md) | Tauri v2 over Electron | Accepted | 2026-08-30 |
| [0003](0003-librqbit-over-libtorrent.md) | librqbit over libtorrent-rasterbar | Accepted | 2026-08-30 |
| [0004](0004-libmpv-over-libvlc.md) | libmpv over libVLC | Accepted | 2026-08-30 |
| [0005](0005-sqlite-fts5-hnsw-over-vector-database.md) | SQLite + FTS5 + HNSW over a vector database | Accepted | 2026-08-31 |
| [0006](0006-ships-empty-source-posture.md) | The ships-empty source posture | Accepted | 2026-08-31 |
| [0007](0007-gpl-3-and-dependency-licence-audit.md) | GPL-3.0, and the dependency licence audit | Accepted | 2026-08-31 |
| [0008](0008-portable-by-default-storage.md) | Portable-by-default storage | Accepted | 2026-08-31 |
| [0009](0009-posture-guard-denylist-design.md) | Posture guard denylist design | Accepted | 2026-08-30 |
| [0010](0010-source-allowlist-and-governance.md) | Source allowlist and its governance | Accepted | 2026-08-30 |
| [0011](0011-fixture-site-tag-redaction.md) | Fixture site-tag redaction policy | Accepted | 2026-08-30 |
| [0012](0012-dev-tooling-language-and-hooks.md) | Dev tooling in Python; hooks via core.hooksPath | Accepted | 2026-08-30 |
| [0013](0013-tmdb-optional-offline-first-catalogue.md) | TMDB is optional; the catalogue is offline-first | Accepted | 2026-08-30 |
| [0014](0014-embedding-artefact-distribution.md) | Embedding artefacts ship via GitHub Releases | Accepted | 2026-08-30 |
| [0015](0015-tier-0-query-embedding.md) | Tier 0 embeds queries but never documents | Accepted | 2026-08-30 |
| [0016](0016-lean-documentation-and-session-profile.md) | Lean documentation and session profile | Accepted | 2026-08-31 |
| [0017](0017-dual-license-extracted-crates.md) | Dual-license the extracted crates; no FFmpeg in subtitle-align | Accepted | 2026-08-31 |
| [0018](0018-tmdb-embedding-text-and-swappable-source.md) | TMDB text in embeddings is inference; text source is swappable | Accepted | 2026-08-31 |
| [0019](0019-movielens-matrix-computed-on-device.md) | Compute the MovieLens item-item matrix on the user's machine | Accepted | 2026-08-31 |
| [0020](0020-solid-player-chrome-region-cutouts.md) | Solid player chrome, cut out of the video window | Accepted | 2026-08-31 |
| [0021](0021-player-composition-architecture.md) | Player composition: still-frame on pause, region cutouts during playback | Accepted | 2026-08-31 |
| [0022](0022-testable-logic-outside-the-tauri-crate.md) | Testable logic lives outside the Tauri crate | Accepted | 2026-08-31 |
| [0023](0023-visual-direction.md) | Visual direction: editorial, near-black, and not AI-generated | Accepted | 2026-09-01 |
| [0035](0035-gitleaks-false-positives-by-value.md) | gitleaks false positives are allowlisted by exact value, and only with an ADR | Accepted | 2026-10-23 |
| [0036](0036-carry-an-unmet-criterion-to-a-named-phase.md) | A built phase may carry an unmet criterion to a named later phase | Accepted | 2026-10-25 |
| [0037](0037-masthead-navigation-and-final-design-overhaul.md) | Navigation moves to a top masthead, and Phase 18 ends with a design overhaul | Accepted | 2026-10-25 |
| [0038](0038-addons-are-remote-services-described-by-a-manifest.md) | An addon is a remote service described by a manifest | Accepted | 2026-11-05 |
| [0039](0039-gitleaks-allowlist-example-candidate-keys.md) | Two example candidate keys are gitleaks false positives | Accepted | 2026-11-05 |
| [0040](0040-autonomous-delivery.md) | Autonomous delivery: Claude decides, builds, verifies and ships | Accepted | 2026-11-05 |
| [0041](0041-xbox-controller-as-a-remote.md) | An Xbox controller drives the whole app, like a remote | Accepted | 2026-11-05 |
| [0042](0042-tv-focus-language.md) | A TV focus language: a white ring, lift, and a living tile | Accepted | 2026-11-06 |
| [0043](0043-tv-keyboard-and-interface-decisions.md) | The TV keyboard, and the interface decisions that lock the app | Accepted | 2026-11-06 |
| [0044](0044-release-polish-and-reading.md) | Release polish, reading formats, and an unsigned release | Accepted | 2026-11-07 |
| [0045](0045-ready-to-watch.md) | Ready to Watch: a fix-first phase, inserted as Phase 16 | Accepted | 2026-11-08 |
| [0046](0046-improvement-backlog.md) | An improvement backlog, scheduled into the phases | Accepted | 2026-11-16 |
| [0047](0047-stremio-addon-protocol.md) | Stremio add-ons speak to the app too | Accepted | 2026-11-17 |
| [0048](0048-posters-keyless-opt-in-and-tmdb.md) | Posters: a keyless image service, opted into, and TMDB with the profile's own key | Accepted | 2026-11-17 |
| [0049](0049-the-fix-list-later-phases-deepen.md) | The author's fix list: what Phase 16 built, and what later phases deepen | Accepted | 2026-11-17 |
| [0050](0050-search-by-meaning-on-a-new-install.md) | Search by meaning downloads itself on a new install | Accepted | 2026-11-17 |
| [0051](0051-the-meaning-index-is-keyed-by-imdb-id.md) | The meaning index is keyed by IMDb id, not by position | Accepted | 2026-11-17 |
| [0052](0052-a-titles-backdrop.md) | A title's backdrop, from the poster sources the person chose | Accepted | 2026-11-17 |
| [0053](0053-search-by-meaning-ships-in-the-installer.md) | Search by meaning ships inside the installer | Accepted | 2026-11-17 |
| [0054](0054-current-on-every-launch.md) | Current on every launch: the catalogue, what it means, and what to recommend | Accepted | 2026-11-18 |
| [0055](0055-countries-and-movements-from-wikidata.md) | Countries and movements from Wikidata, for the discovery engine | Accepted | 2026-11-19 |
| [0056](0056-ratings-and-the-authors-ui-answers.md) | Ratings for any title, and the author's interface answers of 2026-11-20 | Accepted | 2026-11-20 |
| [0057](0057-storage-and-person-search.md) | Disk use, the stream cache, and searching a person | Accepted | 2026-11-21 |
| [0058](0058-browsing-surfaces-follow-the-index.md) | The browsing surfaces follow the Index interpretation | Accepted | 2026-12-24 |
| [0059](0059-trakt-through-each-persons-own-app.md) | Trakt through each person's own Trakt app; sync rules written before code | Accepted | 2026-12-25 |
| [0060](0060-shell-integration-one-manifest-per-user-first.md) | Shell integration: one manifest, per user first, nothing taken from another app | Accepted | 2026-12-25 |
| [0061](0061-the-constrained-test-configuration.md) | The constrained test configuration: a Job Object on this machine, and what measures each budget | Accepted | 2026-12-25 |
| [0062](0062-the-installed-size-counts-the-player.md) | The installed size counts the player: under 200 MB, the player carried and checked | Accepted | 2026-12-26 |
| [0063](0063-the-first-picture-waits-for-the-sound.md) | The first picture waits for the sound: a sleeping sound device's wake is waited for | Accepted | 2026-12-26 |
| [0064](0064-who-is-on-screen.md) | Who is on screen: openly licensed models, the film's own cast, and nothing kept of the frame | Accepted | 2026-12-26 |
| [0065](0065-no-built-in-live-services.md) | No live service is built in: the three free ones do not allow it | Accepted | 2026-12-26 |
| [0066](0066-how-live-television-plays.md) | How a channel is played, paused, recorded and kept | Accepted | 2026-12-26 |
| [0067](0067-what-there-is-to-read.md) | What there is to read is Wikidata's list, and a person's reading is one taste with their films | Accepted | 2026-12-27 |
| [0068](0068-how-a-book-is-opened.md) | How a book is opened, drawn and fetched | Accepted | 2026-12-27 |
| [0069](0069-where-else-to-watch.md) | Where else a title can be watched | Accepted | 2026-12-27 |
| [0070](0070-another-screen.md) | A film on another screen | Accepted | 2026-12-27 |
| [0071](0071-watching-together.md) | Watching together, with no server | Accepted | 2026-12-27 |
| [0072](0072-what-is-anime.md) | What is anime comes from Wikidata, and AniList is asked about what is opened | Accepted | 2026-12-27 |

**0002–0008 record decisions that were already locked in `SPEC.md` §5 before this
repository existed.** They were written in session 0b, after 0009–0015, which is why
their numbers are lower than their dates. The numbers were reserved rather than
allocated on a first-come basis, so that the seed decisions sit in a contiguous
block at the front of the index — which is where someone reading the repository for
the first time will look for them.

**0009–0015 came out of the Phase 0 specification audit** (see `SESSION_LOG.md`
entry 1). Seven contradictions or gaps in `SPEC.md` needed new design before any
code could be written; each was ruled on by the author, recorded here, and only then
amended into the spec, per §2.8's amend-first rule.
