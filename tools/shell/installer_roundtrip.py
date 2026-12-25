"""Phase 21 E1 with the real installer: uninstalling leaves no orphaned registry entries.

On a machine with no sin-e-phile installed (a fresh CI runner; NEVER a machine where the app is installed and used,
whose install this would replace and remove):

1. snapshot every key and value under HKCU\\Software;
2. install silently (`<setup>.exe /S`, per user; a silent install does not start the app);
3. register every switch against the installed exe (`crates/shell/examples/register.rs`), as Settings would;
4. uninstall silently (the NSIS pre-uninstall hook runs `sin-e-phile.exe --unregister-shell`);
5. snapshot again: anything new that names the app is an orphan, and fails the run.

Windows' own records of programs that ran (the MUI cache, the compatibility assistant, UserAssist, BAM, Windows
Search's jump list usage) are not the app's and are not counted: Windows writes them for any program.

    python tools/shell/installer_roundtrip.py [path\\to\\setup.exe]
"""

from __future__ import annotations

import glob
import os
import subprocess
import sys
import time
import winreg

NAMES = ("sin-e-phile", "sinephile")
WINDOWS_OWN = (
    r"\Local Settings\Software\Microsoft\Windows\Shell\MuiCache",
    r"\AppCompatFlags\Compatibility Assistant\Store",
    r"\Explorer\UserAssist",
    r"\Explorer\FeatureUsage",
    r"\Services\bam",
    # Windows Search's record of when a Start menu shortcut's jump list was last used, keyed by its AppUserModelID.
    r"\CurrentVersion\Search\JumplistData",
)
INSTALL_DIR = os.path.join(os.environ.get("LOCALAPPDATA", ""), "sin-e-phile")


def snapshot() -> set[str]:
    """Every key path and every value (name and data) under HKCU\\Software, as lines."""
    out: set[str] = set()

    def walk(path: str) -> None:
        try:
            key = winreg.OpenKey(winreg.HKEY_CURRENT_USER, path, 0, winreg.KEY_READ)
        except OSError:
            return
        with key:
            out.add(f"K {path}")
            i = 0
            while True:
                try:
                    name, data, _ = winreg.EnumValue(key, i)
                except OSError:
                    break
                out.add(f"V {path} :: {name} = {data!r}")
                i += 1
            children = []
            i = 0
            while True:
                try:
                    children.append(winreg.EnumKey(key, i))
                except OSError:
                    break
                i += 1
        for child in children:
            walk(f"{path}\\{child}")

    walk("Software")
    return out


def names_the_app(line: str) -> bool:
    low = line.lower()
    return any(n in low for n in NAMES) and not any(w.lower() in low for w in WINDOWS_OWN)


def run(cmd: list[str]) -> None:
    print("$", " ".join(cmd), flush=True)
    subprocess.run(cmd, check=True)


def main() -> int:
    setup = sys.argv[1] if len(sys.argv) > 1 else next(iter(glob.glob(r"target\release\bundle\nsis\*-setup.exe")), "")
    if not setup or not os.path.exists(setup):
        print("installer_roundtrip: no installer; run `npm run tauri build` first", file=sys.stderr)
        return 2
    if os.path.exists(INSTALL_DIR):
        print(f"installer_roundtrip: {INSTALL_DIR} exists: an installed copy is here, refusing to touch it",
              file=sys.stderr)
        return 2

    before = snapshot()
    print(f"before: {len(before)} lines", flush=True)

    run([setup, "/S"])
    exe = os.path.join(INSTALL_DIR, "sin-e-phile.exe")
    for _ in range(120):
        if os.path.exists(exe):
            break
        time.sleep(1)
    else:
        print("installer_roundtrip: the install did not appear", file=sys.stderr)
        return 1

    run(["cargo", "run", "--quiet", "--release", "-p", "sinephile-shell", "--example", "register", "--", exe])
    during = snapshot()
    added = sorted(line for line in during - before if names_the_app(line))
    print(f"installed and registered: {len(added)} new lines name the app", flush=True)
    if not any("SystemFileAssociations" in line for line in added):
        print("installer_roundtrip: the registration did not happen; nothing would be tested", file=sys.stderr)
        return 1

    # The uninstaller copies itself to %TEMP% and returns at once; wait for it to finish removing the install.
    run([os.path.join(INSTALL_DIR, "uninstall.exe"), "/S"])
    for _ in range(180):
        if not os.path.exists(exe):
            break
        time.sleep(1)
    time.sleep(3)

    after = snapshot()
    orphans = sorted(line for line in after - before if names_the_app(line))
    print(f"after uninstalling: {len(after)} lines, {len(orphans)} new lines naming the app", flush=True)
    for line in orphans:
        print("  ORPHAN", line)
    if orphans:
        return 1
    print("E1: uninstalling left no orphaned registry entries.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
