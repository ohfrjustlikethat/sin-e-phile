# Phase 21 — learning notes

## 1. What we built

- **Registrations that undo themselves** (21.1, E1): "Play in sin·e·phile" and "Add to library" in Explorer, optional
  file associations, the `magnet:` link, start with Windows, all written from one manifest under the person's own
  registry hive and recorded, so Settings' Remove and the uninstaller delete exactly what was written (ADR-0060).
  Single instance, with a second launch's arguments handed to the running app. A CI round trip installs, registers,
  uninstalls and diffs the registry: nothing left behind.
- **The taskbar and the media keys** (21.2): System Media Transport Controls (title, year, poster; media keys, the
  volume flyout), a jump list of Continue watching, taskbar progress for downloads, a thumbnail toolbar, Windows'
  notifications when the window is away, and the PC kept awake while a film plays (I18).
- **Voice search** (21.3): Windows' own offline speech on every tier; on Tier 2, Whisper on ONNX Runtime
  (`crates/whisper`, D100), behind a 79 MB button, hearing the microphone through WASAPI.
- **Explorer thumbnails** (21.4, E4): a COM DLL that gives a library film its poster, marked when watched, and hands any
  other video to Windows' own thumbnailer. Overlays were not built: all 11 of Windows' slots are taken (R5).
- **High DPI** (21.5): the native player window's edges rounded so it meets the page at 100, 150 and 200%.
- **The library and downloads** (21.6): a screenshot key, the sound output and passthrough, `.nfo` ids, library health,
  a drive not connected kept, two-episode files, a season IMDb splits off placed by TMDB's numbering, a storage rule,
  seeding rules, asking before quitting mid-download (and the tray), remapped keys and buttons, the pad's system menu,
  start in TV mode, and watched folders said in Settings.

## 2. Why

- **One manifest, recorded writes, per user first** (ADR-0060): a cleanup that guesses what was written either leaves
  litter or deletes another app's keys. Recording each key and value as it is written makes removal exact, and HKCU
  needs no administrator.
- **A DLL in Explorer is a guest**: it runs inside Explorer's process, so a panic must never unwind into it, and it must
  say when it may be unloaded (only when nothing it made is alive).
- **Windows' own thumbnailer only takes an item, not a stream**: so ours takes an item too, and opts out of process
  isolation, or it could not chain to Windows' for files it does not know.
- **Whisper on Tier 2 only**: one forward pass of the encoder and a dozen of the decoder is fine on a fast CPU and too
  slow on Tier 0; Windows' speech is the everywhere engine. The model is fetched only when asked, with its size (ADR-0014).
- **Live microphone capture is not tested automatically**: a test opening the author's microphone would record them
  unasked; the end-of-speech rule and Whisper are tested from files instead.
- **A paused download does not keep the app open**: it waits for the person, not for the app.
- **A numbering under another series** (I30): TMDB calls Twin Peaks' 2017 run season 3; IMDb makes it its own series.
  Recording TMDB's numbering under the series the files are on lets identification find the episode without pretending
  the catalogue is other than it is.

## 3. New concepts

- **Writing a registry path one key at a time, remembering what was created** — `crates/shell/src/reg.rs:83`
  (`create_path`); **register, rolling back on failure** — `crates/shell/src/lib.rs:312`; **removing what was
  recorded** — `crates/shell/src/lib.rs:404`.
- **Never take another app's key** — `crates/shell/src/lib.rs:131` (`current_thumbnailer`: HKCU, then HKLM).
- **Arguments as a closed set** (a link accepted only if it starts `magnet:?`) — `crates/shell/src/args.rs:43`.
- **Handling a launch before the window exists** — `src-tauri/src/commands/shell.rs:55` (`first_launch`).
- **A COM server's two exports** — `crates/shell-ext/src/lib.rs:64` (`DllGetClassObject`), `:86` (`DllCanUnloadNow`).
- **Chaining to another COM object** — `crates/shell-ext/src/thumb.rs:278` (`chained`).
- **A panic stopped at the boundary** — `crates/shell-ext/src/thumb.rs:347` (`catch_unwind`).
- **A bitmap's two orientations** — `crates/shell-ext/src/thumb.rs:240` (`mark_bitmap`).
- **Writing an index atomically** (to a temporary file, then rename) — `crates/shell/src/index.rs:20`.
- **WinRT from Rust: the media transport controls** — `crates/desktop/src/win.rs:117` (`MediaControls`).
- **Subclassing a window to hear its messages** — `crates/desktop/src/win.rs:221` (`SetWindowSubclass`).
- **The app's identity for the taskbar** — `crates/desktop/src/win.rs:407` (`set_app_id`).
- **A power request** (keep the display on) — `crates/desktop/src/win.rs:30`; **a grace before letting go** —
  `crates/desktop/src/awake.rs:5`.
- **Physical pixels from logical ones, edges rounded, not sizes** — `crates/player/src/host.rs:377` (`physical`).
- **Enabling a privilege the account holds** — `crates/desktop/src/win.rs:619` (`enable_privilege`).
- **The Recycle Bin, not deletion** — `crates/desktop/src/win.rs:579` (`recycle`).
- **SAPI's in-process recogniser with a phrase grammar** — `crates/voice/src/sapi.rs:107` (`listen`).
- **A log-mel spectrogram** (STFT, mel filters, log, floor) — `crates/whisper/src/mel.rs:74` (`log_mel`).
- **Greedy decoding with masks** — `crates/whisper/src/decode.rs:32` (`next`); **a loop cut to once** — `:53`.
- **WASAPI shared-mode capture with Windows converting the format** — `crates/voice/src/mic.rs:28` (`record`).
- **End of speech from loudness** (the room's level, a floor) — `crates/voice/src/speech_end.rs:46` (`piece`).
- **A tap and a hold from one button** — `src/lib/gamepad.ts:298` (`holdStep`).
- **Preventing a window's close, deciding asynchronously** — `src-tauri/src/lib.rs:325`;
  `crates/downloads/src/closing.rs:49` (`closing`).
- **A numbering that names its series** — `crates/persistence/src/repositories/episodes.rs:157` (`COALESCE`);
  **asking a source only for what the catalogue lacks** — `crates/library/src/split.rs:53` (`place`).
- **Reading an id out of loose text** — `crates/library/src/nfo.rs:15` (`ids`).
- **Ordering copies by what matters** (pixels, codec, bytes) — `crates/library/src/health.rs:82` (`better`).
- **Seeding by ratio in integers** (tenths) — `crates/torrent/src/engine.rs:57` (`seeding_done`).
- **Clearing to a budget, never what is unwatched** — `crates/downloads/src/storage.rs:78` (`to_clear`).
- **A swap keeps every action reachable** — `src/lib/controls.ts:110` (`assignKey`).
- **A quiet period before deleting what has gone** — `crates/library/src/scan.rs:76` (`QUIET_DAYS`).

## 4. Five questions

1. Settings' "Remove from Windows" and the uninstaller both remove the registrations. Why do they read a record of
   what was written rather than the manifest, and what would deleting by the manifest do to a key another app had
   taken since?
2. The thumbnail DLL opts out of process isolation (`DisableProcessIsolation`). What does Windows' own video
   thumbnailer refuse that forced this, and what is the cost of running inside Explorer rather than beside it?
3. Whisper given only silence tends to make words up. Where in the voice key is it never given silence, and why is the
   room's level learnt rather than fixed?
4. A Menu press used to open Settings at once; now it opens on release. Why was that needed for the hold, and why does
   a hold still open the system menu over the on-screen keyboard, which took the press?
5. TMDB's numbering for Twin Peaks' season 3 is recorded under the 1990 series. Why does `resolve_seasonal` look for it
   with `COALESCE(n.series_id, e.series_id)`, and why does the split pass never ask TMDB about a season the catalogue
   already holds?
