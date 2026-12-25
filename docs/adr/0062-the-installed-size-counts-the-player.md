# 0062 — The installed size counts the player: under 200 MB, the player carried and checked

- **Status:** Accepted 2026-12-26. The author, asked P15 (docs/DECISIONS_PENDING.md): "P15 yes" (option 1).
- **Date:** 2026-12-26
- **Phase:** 22
- **Amends:** `SPEC.md` section 2.3, the row "Installed size": under 120 MB becomes **under 200 MB, the player included**,
  optional models and downloaded artefacts still excluded; sizes as Windows counts them (1 MB = 1,048,576 bytes).

## Context

Section 2.3 budgeted the installed app at under 120 MB. The player it must carry (libmpv, a locked technology, D65) is
121.1 million bytes on its own; the app's exe was 81.9 million at Phase 22. P15 put the choice to the author: count the
player in a new number, build a smaller libmpv (days of cross-compiled C toolchain, a build to keep working, a saving
guessed, not measured), or leave the budget unmet. The author chose the first.

Checking what an install holds, for this decision, found worse than size: **the installer did not carry libmpv at
all.** The author's installed copy (an exe, the uninstaller, `data/`, `meaning/`) played only because the player's last
fallback is a path to this repository compiled into the exe (`sinephile_player::dll_path`, for development and tests);
on any other machine an installed copy would have had no player.

## Decision

1. **The budget is under 200 MB installed, the player included**, optional downloads excluded (search by meaning's
   model and meaning file, which the release installer carries in `meaning/` by ADR-0053, are optional by section 2.7
   and stay outside it).
2. **The installer carries `libmpv-2.dll` beside the exe** (`src-tauri/tauri.conf.json`, `bundle.resources`), the first
   place `dll_path` looks.
3. **`tools/bundle/check_size.py` runs before every bundle** (`beforeBundleCommand`): it refuses an installer without
   the player, or over the budget. Its self-test proves both refusals.
4. **Release builds use fat LTO over one codegen unit** (`[profile.release]`): the exe 81.9 MB to 73.9 MB (-9.7%), at
   a longer release link (a clean release build 438 s). With it the installed app is 195.1 million bytes, **186 MB as
   Windows counts**, 14 MB under the budget.

## Consequences

- The exe grows a little most phases; the bundle check is what makes the growth seen. If it nears the budget, the
  options are those P15 listed (a smaller libmpv, measured first), never a quiet amendment.
- `dll_path`'s repository fallback stays for development and tests; the bundle check is what keeps an installer from
  depending on it.
- Release builds take longer (LTO links the whole program at once); the eval and measurement builds pay it too.
