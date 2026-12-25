# 0060 — Shell integration: one manifest, per user first, nothing taken from another app

- **Status:** Accepted 2026-12-25 (ADR-0040: a default taken, reversible; listed in the next report).
- **Date:** 2026-12-25
- **Phase:** 21
- **Amends:** nothing in `SPEC.md`. Follows ADR-0044 (the release is unsigned), §2's portable default and R5 (the icon
  overlay limit).

## Context

Phase 21 registers the app with Windows: Explorer verbs, optional file associations, the `magnet:` scheme, start with
Windows, and the "ambitious part": thumbnails, property columns and watched overlays for library files. E1 asks that
every registration be cleanly reversible, uninstalling included. What Windows allows, checked 2026-12-25 (Microsoft
Learn: how-to-register-icon-overlay-handlers, prophand-reg-dist, thumbnail-providers, default-programs,
context-menu-handlers; the Windows blog on Windows 11's context menu, 2021-07-19; KB 3106961):

- **Per user (HKCU\Software\Classes), no elevation:** ProgIDs, static verbs ("you can register any custom verbs under
  the HKEY_CURRENT_USER\Software\Classes subkey ... elevated permission is not required"), URL schemes, thumbnail
  providers (they follow ordinary file associations), COM classes (HKCR merges HKCU over HKLM), Default Programs
  `Capabilities` ("either HKEY_CURRENT_USER or HKEY_LOCAL_MACHINE"), and `Run` for start with Windows.
- **Machine only (HKLM), elevation needed:** icon overlay identifiers
  (`HKLM\...\Explorer\ShellIconOverlayIdentifiers`) and the property handler mapping
  (`HKLM\...\PropertySystem\PropertyHandlers\<.ext>`).
- **Defaults are the person's:** no public API sets a default handler on Windows 10 or 11; an app registers as a
  candidate and opens the default-apps settings. "An application should never reclaim a default without asking the
  user."
- **Windows 11's top-level menu** shows `IExplorerCommand` verbs from a signed package (a sparse package gives an
  unpackaged app identity). Registry verbs appear under "Show more options". The release is unsigned (ADR-0044), and a
  self-signed certificate would have to be trusted machine-wide by each person.
- **Overlays:** 15 slots, 4 the system's, about 11 for handlers, taken in key-name order; vendors prefix spaces to come
  first. On the development machine all 11 are taken (OneDrive 7, a vendor's 3, Enhanced Storage 1).

## Decision

1. **One manifest.** `crates/shell` describes every key and value the app may write, as data: verbs, ProgIDs,
   associations, the scheme, `Run`, the COM classes and the machine-wide keys. Registering writes from it and records
   in `HKCU\Software\sin-e-phile\Shell\Written` exactly what it created; removing deletes exactly that and nothing
   else. Settings' **Remove from Windows**, the uninstaller (an NSIS pre-uninstall hook running
   `sin-e-phile.exe --unregister-shell`) and the tests run the same code. E1 is verified by exporting the hives before
   registering and after removing: the difference is empty.
2. **Per user first.** Everything that can live in HKCU does: no prompt, nothing outside the person's own profile,
   consistent with the portable default. The NSIS installer stays per user.
3. **Never take what belongs to another app.** A key that already exists is never overwritten or deleted. For file
   types and `magnet:`, the app registers as a candidate (its ProgIDs, `Capabilities`, `RegisteredApplications`) and
   opens Windows' default-apps page for the person to choose; only a scheme no app has claimed gets the app's class
   key directly. A ProgID's verbs add "Play in sin-e-phile" and "Add to library" beside whatever opens the file.
4. **Machine-wide parts are one opt-in, elevated.** Overlays and property columns are offered together as "Explorer
   extras (needs administrator)": one UAC prompt runs the app with `--register-shell-machine`, which writes the HKLM
   keys from the same manifest and records them; removing them asks again. The uninstaller removes them when the
   record says they exist (a prompt at uninstall, only then).
5. **Overlays do not push others out.** The app's overlay keys sort by their plain names, with no leading spaces.
   Before registering, the app counts the overlays ahead of its own and says plainly when Explorer will not show them
   (as on the development machine). The watched mark is drawn into the thumbnail as well, which needs no overlay slot
   (E4's own clause: the limit documented, the rest shipped).
6. **Shell extensions chain to what was there.** The thumbnail provider and property handler (a COM DLL, `cdylib`,
   built in the workspace and shipped beside the exe) answer for files in the library and hand every other file to
   the handler that was registered before them (its CLSID kept in the manifest's record), so Explorer is never worse
   for a file the app does not know. They read the library read-only, from the data directory recorded at
   registration.
7. **Windows 11's top-level menu is not attempted** while the release is unsigned: on Windows 11 the verbs are under
   "Show more options", on Windows 10 at the top. Signing is ADR-0040's to reserve (money, accounts).
8. **Single instance** with `tauri-plugin-single-instance` (pinned): a second launch, from a verb, an association or a
   `magnet:` link, forwards its arguments to the running window and exits.

## Consequences

- E1 has one code path to test, against a scratch root in CI and against the real hives in the author's batch.
- Nothing the app does can change which app opens a file without the person choosing it in Windows.
- Overlays will often not show (any PC with OneDrive), and the app says so rather than fighting for a slot.
- Property columns and overlays cost one administrator prompt each way; everything else costs none.
