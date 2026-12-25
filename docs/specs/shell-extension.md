# The Explorer extension (Phase 21, 21.4; ADR-0060)

Library films show their poster in Explorer, with a mark when watched; every other video keeps Windows' own thumbnail.

## 1. Parts

- `crates/shell/src/index.rs`: the **thumbnail index**, a small UTF-8 file the app keeps in its data folder
  (`shell/thumbnails.tsv`): one line per library file, `name<TAB>size<TAB>poster path or empty<TAB>watched 0|1`. The
  app rewrites it after a library scan, after a viewing ends, and at launch. The extension reads it, and nothing else of
  the app's: no database is opened inside Explorer.
- `crates/shell-ext` (a `cdylib`, `sinephile_shell_ext.dll`, beside the exe): a COM thumbnail provider
  (`IThumbnailProvider` with `IInitializeWithItem`). Microsoft prefers `IInitializeWithStream`, which runs in Windows'
  isolated process, but Windows' own video provider, which every file the app does not know is handed to, takes only a
  shell item (probed: `crates/shell-ext/examples/probe.rs`); a stream cannot be handed on, so every other video would
  lose its thumbnail. So the provider takes the item, registration sets `DisableProcessIsolation`, and each call runs
  under `catch_unwind`, so a panic is an error to Explorer, never an unwind into it.
- `crates/shell`'s manifest, a fifth switch ("Posters as Explorer thumbnails"): the provider's class under
  `HKCU\Software\Classes\CLSID`, its key under each video type's `ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}` in
  `HKCU\Software\Classes` (shadowing Windows' own for this account only), and where the index is and which provider was
  there before (`HKCU\Software\sin-e-phile\Shell\Thumbnails`). Taken back like everything else (E1).

## 2. A thumbnail

1. Windows gives the file as a shell item; its name and size are looked up in the index (name compared without case).
2. A library file with a poster: the poster is decoded with Windows Imaging (WIC), scaled to fit the size asked, and,
   when watched, a small mark drawn in its corner (a white tick on a dark disc). A 32-bit DIB with alpha, as asked.
3. Anything else, or a library file without a poster: the item goes to the provider that was registered before
   (Windows' own video thumbnailer, `{9DBD2C50-62AD-11D0-B806-00C04FD706EC}` on Windows 11), and its picture is returned,
   with the mark drawn in when the file is a watched library file. Explorer is never worse for a file the app does not
   know. If that provider fails, so does this one, and Explorer shows the file's icon as before.

## 3. Not here

- **Icon overlays** (E4): Explorer shows about 11 handler overlays, taken in key-name order; on the development machine
  all are taken (OneDrive 7, a vendor's 3, Enhanced Storage 1), as on most Windows 11 PCs, which ship OneDrive. The
  app does not push other apps out by naming its keys with leading spaces (ADR-0060). The watched mark drawn into the
  thumbnail is what shows instead. Documented under E4's own clause.
- **Property columns**: a property handler is registered only under `HKLM` (administrator), must stand in for Windows'
  own handler for every video file, and a "Watched" column needs a property schema registered machine-wide; carried
  with its reason (Phase 21's close).
