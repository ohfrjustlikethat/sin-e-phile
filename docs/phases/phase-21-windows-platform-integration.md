# Phase 21 — Windows Platform Integration

**Status:** in_progress · **Depends on:** 12, 19 · **Sessions:** 2–3

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

It stops feeling like a web app in a window and starts feeling like a Windows application.

## Deliverables

**Voice search** (ADR-0043): the TV keyboard's voice key, using Windows' own offline speech recognition on every tier and Whisper instead on Tier 2; nothing leaves the PC. **Explorer context menu**: right-click any video file → "Play in sin-e-phile" / "Add to library" (registered properly, and cleanly removable). **File associations**: optional handler registration for `.mkv`, `.mp4`, `.avi`, `.mov`, `.webm`, and — importantly — the `magnet:` protocol, so a magnet link clicked anywhere opens sin-e-phile. **Watched folders** with live `ReadDirectoryChangesW` monitoring (from Phase 12), surfaced properly in Settings. **Taskbar and shell**: jump list with Continue Watching entries and quick actions; taskbar progress during downloads; thumbnail toolbar with playback controls; **System Media Transport Controls** so keyboard media keys, the Windows volume flyout, and Bluetooth remotes all control playback with correct now-playing metadata and artwork. **Deep shell integration** (the ambitious part): an Explorer thumbnail/preview handler for library files, rich property columns (title, year, watched status, rating), and watched/unwatched icon overlays on library folders. Single-instance enforcement with argument forwarding. Optional start-with-Windows. Proper high-DPI and multi-monitor handling. Windows notifications for completed downloads and newly-available watchlist items.

## Exit criteria

- [x] **E1** Every registration is cleanly reversible; uninstalling leaves no orphaned registry entries. Verify this.
- [ ] **E2** Media keys control playback with correct metadata in the Windows volume flyout. — *carried to Phase 22*
- [ ] **E3** Clicking a magnet link in a browser opens sin-e-phile and starts resolving. — *carried to Phase 22*
- [x] **E4** Icon overlays appear in Explorer for library files. (If the overlay-handler slot limit blocks this, document the limitation honestly and ship the rest.)
- [ ] **E5** Correct rendering at 100%, 150%, and 200% DPI, and across two monitors with different scaling. — *carried to Phase 22*

## Subtasks

- [x] **21.0** Plan and decisions: an ADR for shell integration (every registration per user under HKCU, written from one manifest that Settings' Remove from Windows and the uninstaller both read, so E1's 'cleanly reversible' is one code path; the overlay handler slot limit (R5); shell extensions as a separate COM DLL crate); the phase's order; Phase 20's author batch re-asked. DONE 2026-12-25: ADR-0060 (one manifest in crates/shell, recorded writes, removal deletes exactly those; per user first; never take a key another app holds, defaults left to the person; overlays and property columns one elevated opt-in; overlays without leading spaces, said when hidden, the watched mark drawn into thumbnails too; extensions chain to the previous handler; no Windows 11 top-level menu while unsigned; tauri-plugin-single-instance). R5 triggered: 11 of 11 overlay slots taken on the development machine. Phase 20's author batch re-asked in the report.
- [x] **21.1** Registrations (E1, E3): Explorer's 'Play in sin-e-phile' and 'Add to library', optional associations for .mkv .mp4 .avi .mov .webm, the magnet: protocol, start with Windows; single instance with the arguments forwarded to the running app; all added and removed from Settings and by the uninstaller, verified by a registry diff (nothing left after removal). DONE 2026-12-25 (f787fb6, 3d8479e, 3f91648, 884c8ca, 85bef3b): crates/shell's manifest with recorded writes and exact removal, never taking another app's keys; tauri-plugin-single-instance =2.4.0 (the newest that keeps Tauri 2.11.5) forwarding verbs, files and magnet: links; Settings, About, Windows; the NSIS hooks. E1 met (the scratch tests, the real HKCU, the real installer on a fresh runner). E3 is built (a clicked link resolves through torrent::play::prepare and plays); a browser click on the author's PC is theirs to check, and magnet: is held by another app there, so sin-e-phile is offered in Windows' default apps.
- [x] **21.2** Shell and taskbar (E2): System Media Transport Controls with title, year and artwork (media keys, the volume flyout, Bluetooth remotes); a jump list of Continue watching and quick actions; taskbar progress for downloads; a thumbnail toolbar; notifications for finished downloads and newly available list titles; I18 the display kept awake while playing, allowed to sleep ten minutes into a pause (powercfg /requests). DONE 2026-12-25 (01516ce, 38ee0f8, c154ad7, 4522dd7): crates/desktop decides, tested and seen to fail: I18's display request (playing, and the first ten minutes of a pause), the media flyout's lines (a film over its year, a series over its season and episode), the taskbar's one bar for downloads, the jump list (Continue watching, Search, Surprise me, Downloads, as launches), toast XML escaped; win.rs carries them out: the System Media Transport Controls with the poster, media keys back as the player's own intents, the thumbnail toolbar and the bar on the window's thread (ITaskbarList3 is apartment-threaded), Windows notifications under the installer's AppUserModelID. Read back in the real window (debug build, scratch data, a silent test pattern): Windows' session manager reported dev.sinephile.app, the title, Playing; play/pause sent through the session paused and resumed the film (status 4, 5, 4). For the author: the flyout with a library film (year, poster), the media keys themselves, the jump list, the toolbar on hover, a notification, powercfg /requests (administrator).
- [x] **21.3** Voice search (ADR-0043): the TV keyboard's voice key with Windows' own offline speech recognition on every tier, Whisper on Tier 2 (tiers.rs), nothing leaving the PC; measured on the search set. DONE 2026-12-25: Windows' own speech (68349f4; titles found first 26/43), and Whisper on Tier 2 (crates/whisper 61badb6, voice key 0ac8852): base.en quantised on ONNX Runtime, behind a 79 MB button, WASAPI capture with an end-of-speech rule; eval voice --whisper: titles found first 33/43 = 76.7%, word accuracy 72.9%, slowest 324 ms (docs/eval-results.md). D100's subtitle half carried to Phase 23.
- [x] **21.4** Deep shell integration (E4): a thumbnail and preview handler for library files, property columns (title, year, watched, rating) and watched/unwatched icon overlays, in a COM DLL crate registered and removed with the rest; the overlay slot limit documented honestly where it blocks. DONE 2026-12-25 (2775843, 4c7b7b8, c4d3780, 987771a): the thumbnail index the app keeps; sinephile_shell_ext.dll (posters scaled with WIC and marked when watched, every other file handed to Windows' own video provider, IInitializeWithItem because that provider takes nothing else, so out of process isolation, panics caught, unloadable when idle), tested in-process; the fifth switch in Settings registering it per user (62 values, the real hive identical after); npm run release and the installer CI carry the DLL. E4 met under its clause (11 of 11 overlay slots taken). Property columns: D102.
- [x] **21.5** High DPI and two monitors (E5): per-monitor awareness, the native player window placed and scaled correctly at 100, 150 and 200% and across monitors of different scaling; measured headless where it can be and in the real window by the author. DONE 2026-12-25 (9bd4c2f, adbcde5): per-monitor v2 confirmed (tao); edge rounding for the video window at fractional scales; the page re-places it when only the scale changes; shots.mjs --dpi at 100, 150, 200 %. The real window at each scale and on two monitors is the author's (E5's batch).
- [x] **21.6** The library and downloads, Appendix F for Phase 21 (fourteen items; I18 done in 21.2, 01516ce): watched folders surfaced in Settings; I16 a screenshot key; I17 audio output device and passthrough; I26 .nfo ids as the strongest signal; I27 library health; I28 drive not connected; I29 two-episode files; I30 shows IMDb splits mapped with TMDB's numbering; I48 a storage rule; I49 seeding rules; I50 ask before quitting mid-download, optionally keep downloading in the tray; I62 remap keys and pad buttons; I63 start in TV mode (--tv, and a controller at launch); I64 a pad system menu (hold Menu). DONE 2026-12-25: I18 (01516ce), I63 (b299c83), I16 (4f674a3), I17 (d2a5d2d), I28 (6fb7470, D74 paid), I29 (691ce89, D73 paid), I49 seeding rules (9d5323d, migration 0043), I48 storage rule (5c41ac0), I26 .nfo ids (01020af), I27 library health (58b2056), I64 pad system menu (57d0d6c), I50 quit asks / tray (2a89b1f), watched folders in Settings (09793e7), I30 split seasons by TMDB's numbering (a84c65f, migration 0044, D85 paid), I62 remap keys and pad buttons (5e5f95e).
- [ ] **21.7** Close: learning note (shell extensions and COM, the registry and cleanup, SMTC, DPI awareness, the overlay limit), HOW_IT_WORKS, README, the author batch (DPI, media keys, a magnet link from a browser, overlays in Explorer, the uninstall registry check, plus what Phase 20 carried in), regression check, merge and tag phase-21.

## Improvements assigned (SPEC.md Appendix F)

Deliverables, not exit criteria: each is done or carried by name at close (ADR-0046).

- [x] **I16** (S) A screenshot key, saved to Pictures, with or without subtitles · `4f674a3`
- [x] **I17** (M) A choice of audio output device, and passthrough to a receiver · `d2a5d2d`
- [x] **I18** (S) The display kept awake while playing and allowed to sleep when paused ten minutes, verified with `powercfg /requests` · `01516ce`
- [x] **I26** (M) `.nfo` files (an IMDb or TMDB id inside) read as the strongest identification signal · `01020af`
- [x] **I27** (M) Library health: duplicates (keep the better copy), episodes missing from a season, files that will not play · `58b2056`
- [x] **I28** (S) A drive that is not connected shows its films as "drive not connected", not gone; missing files purged after a quiet period (D74) · `6fb7470`
- [x] **I29** (S) A file holding two episodes is offered for both (D73) · `691ce89`
- [x] **I30** (M) A show IMDb splits where others do not (D85), mapped with TMDB's numbering when a key is present · `a84c65f`
- [ ] **I31** (L) Optional rename-and-organise: off by default, a preview first, an undo log
- [x] **I48** (S) A storage rule: keep downloads under N GB, delete watched first, automatically · `5c41ac0`
- [x] **I49** (S) Seeding rules: by ratio or by time, a default and per download · `9d5323d`
- [x] **I50** (M) Ask before quitting mid-download; optionally keep downloading in the tray · `2a89b1f`
- [x] **I62** (M) Remap keys and pad buttons · `5e5f95e`
- [x] **I63** (S) Start in TV mode: a `--tv` flag, and when a controller is connected at launch · `b299c83`
- [x] **I64** (S) A pad system menu (hold Menu): switch profile, Settings, exit, sleep or shut down the PC · `57d0d6c`

## Risks named by this phase

- **R5** — Windows shell integration hits platform limits

## Learning note

Windows shell extensions and COM; the registry and why cleanup matters; SMTC; DPI awareness; the shell icon overlay limit and why so many apps fight over it.

---

<!-- subtask log: appended during the phase -->

## Work log
- **21.0** Plan and decisions: an ADR for shell integration (every registration per user under HKCU, writte
- **21.2** Shell and taskbar (E2): System Media Transport Controls with title, year and artwork (media keys · `4522dd7`
- **21.1** Registrations (E1, E3): Explorer's 'Play in sin-e-phile' and 'Add to library', optional associat · `85bef3b`
- **21.4** Deep shell integration (E4): a thumbnail and preview handler for library files, property columns · `987771a`
- **21.5** High DPI and two monitors (E5): per-monitor awareness, the native player window placed and scale · `adbcde5`
- **21.6** The library and downloads, Appendix F for Phase 21 (fourteen items; I18 done in 21.2, 01516ce):
- **21.3** Voice search (ADR-0043): the TV keyboard's voice key with Windows' own offline speech recognitio · `0ac8852`
