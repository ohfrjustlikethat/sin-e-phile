# Shell integration (Phase 21, ADR-0060)

How sin-e-phile registers with Windows and takes it all back. Code: `crates/shell` (registry, manifest, launch
arguments), `src-tauri/src/commands/shell.rs` (wiring), `src/features/settings/WindowsIntegration.tsx`,
`src/app/launches.ts`, `src-tauri/windows/hooks.nsh`.

## 1. What is written (per user, HKCU, no elevation)

| Switch (Settings, About, Windows) | Keys and values |
|---|---|
| Play in sin-e-phile and Add to library | `Software\Classes\SystemFileAssociations\<ext>\shell\sin-e-phile.play` and `.add`, each with `command` (`"<exe>" --play "%1"`, `--add-to-library "%1"`), for `.mkv .mp4 .avi .mov .webm` |
| Offer for video files | ProgID `Software\Classes\sin-e-phile.video` (open: `--play "%1"`), a value in each type's `OpenWithProgids`, `Software\sin-e-phile\Capabilities\FileAssociations`, `Software\RegisteredApplications\sin-e-phile` |
| Offer for magnet links | ProgID `Software\Classes\sin-e-phile.magnet` (`URL Protocol`, open: `--open-link "%1"`), `Capabilities\UrlAssociations\magnet`; the scheme's own class `Software\Classes\magnet` only when no app holds it (HKCU or HKLM) |
| Start with Windows | `Software\Microsoft\Windows\CurrentVersion\Run\sin-e-phile` = `"<exe>" --minimized` |

## 2. The record, and taking back

1. Every key created (one level at a time, so parents too) is recorded as `K\t<key>`; every value added to a key not
   named for the app as `V\t<key>\t<name>`. The record is `Software\sin-e-phile\Shell\Written`, rewritten after each
   value, so an interruption still leaves a complete record.
2. A value already present outside the app's own keys is another app's: kept, never overwritten (`Report.kept`).
3. Removal deletes the recorded values, then the recorded keys deepest first: a key named `sin-e-phile...` with its
   tree; any other created key (`SystemFileAssociations\.mkv`, `OpenWithProgids`) only if nothing is left in it.
4. A registration that fails part-way takes back what it wrote before returning the error.
5. Registering again first takes back the last registration, so the result is exactly the switches now on.
6. Looking (does a key exist, what does it hold) opens read-only; only writing asks for write access.

## 3. Launches

`crates/shell/src/args.rs::parse`: `--play <path>`, `--add-to-library <path>`, `--open-link <magnet:?...>` (anything
else as a link is an ordinary start), `--minimized`, `--unregister-shell`, or a lone video path. The first launch
keeps its request for the window (`launch_request`); a second launch is forwarded by `tauri-plugin-single-instance`
(`shell-launch` event) and exits. `--unregister-shell` runs before any window and exits; the NSIS pre-uninstall hook
calls it. A link resolves through `torrent::play::prepare` (only the chosen file fetched) and plays.

## 4. Verified

- `crates/shell/tests/registry.rs` against a scratch HKCU subtree: the round trip, another app's keys untouched, a
  shared key kept when another app added to it, idempotence, a moved copy, a failed registration rolled back, and
  read-only looks at HKLM.
- `cargo run -p sinephile-shell --example roundtrip` on the real HKCU (2026-12-25): 51 values written, the magnet
  class kept (another app holds it), after removal the 274 lines over every touched path identical.

## 5. Not here (ADR-0060)

Windows 11's top-level menu (needs a signed package); defaults (the person chooses in Windows' default apps);
overlays and property columns (HKLM, one elevated opt-in, 21.4).
