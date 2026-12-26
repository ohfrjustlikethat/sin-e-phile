"""Refuse to bundle an installer that would not play, or that is over its size budget (ADR-0062, SPEC.md section 2.3).

Run by Tauri before it bundles (`beforeBundleCommand`), so the release exe exists. The installed app is the exe, the
player (`libmpv-2.dll`, carried beside it: an installed copy found it only through a path to this repository compiled
into the exe, so on any other machine nothing would play), and the Explorer extension when the release carries it.
Search by meaning's model and meaning file (`meaning/`) are optional downloads by section 2.7 and are not counted.

Usage: python tools/bundle/check_size.py [repository root]   ·   python tools/bundle/check_size.py --selftest
Stdlib only (ADR-0012).
"""

import os
import sys
import tempfile

BUDGET_MB = 200  # as Windows counts: 1 MB = 1,048,576 bytes (ADR-0062)
MB = 1_048_576
REQUIRED = [
    os.path.join("target", "release", "sin-e-phile.exe"),
    os.path.join("lib", "libmpv-2.dll"),
]
OPTIONAL = [os.path.join("target", "release", "sinephile_shell_ext.dll")]


def check(root):
    """(problems, megabytes counted)."""
    problems, total = [], 0
    for rel in REQUIRED:
        path = os.path.join(root, rel)
        if not os.path.isfile(path):
            problems.append(f"{rel} is missing: the installer would not carry it")
            continue
        total += os.path.getsize(path)
    for rel in OPTIONAL:
        path = os.path.join(root, rel)
        if os.path.isfile(path):
            total += os.path.getsize(path)
    mb = total / MB
    if mb >= BUDGET_MB:
        problems.append(f"the installed app is {mb:.1f} MB, over the {BUDGET_MB} MB budget (section 2.3, ADR-0062)")
    return problems, mb


def selftest():
    with tempfile.TemporaryDirectory() as d:
        problems, _ = check(d)
        assert any("libmpv-2.dll is missing" in p for p in problems), problems
        for rel, size in [(REQUIRED[0], 80_000_000), (REQUIRED[1], 115_000_000)]:
            os.makedirs(os.path.dirname(os.path.join(d, rel)), exist_ok=True)
            with open(os.path.join(d, rel), "wb") as f:
                f.truncate(size)
        problems, mb = check(d)
        assert problems == [] and 185 < mb < 187, (problems, mb)
        with open(os.path.join(d, OPTIONAL[0]), "wb") as f:
            f.truncate(25_000_000)
        problems, _ = check(d)
        assert any("over the 200 MB budget" in p for p in problems), problems
    print("check_size: selftest passed")
    return 0


def main(argv):
    if argv == ["--selftest"]:
        return selftest()
    root = argv[0] if argv else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
    problems, mb = check(root)
    for p in problems:
        print(f"check_size: {p}", file=sys.stderr)
    if problems:
        return 1
    print(f"check_size: the installed app is {mb:.1f} MB (budget {BUDGET_MB} MB), the player carried")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
