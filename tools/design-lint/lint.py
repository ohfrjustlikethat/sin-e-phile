"""tools/design-lint — §9.0's banned list, checked (Phase 19, E10).

A design lint can catch the banned list; it can never catch §9.0's test ("would this pass as a MUBI or Criterion
screen?"), which is the author's (E13). What it catches, in src/ (tests aside, comments aside):

  gradient   a gradient, unless marked as a legibility scrim over artwork, a mask or a fill boundary
  shadow     a shadow used for depth (box-shadow, Tailwind's shadow-* and drop-shadow)
  3d         a 3D transform (perspective, rotateX/Y, translate3d, preserve-3d)
  palette    Tailwind's default colours (bg-blue-500): colours come from the tokens
  radius     a radius other than the design's two (0 and 2px): Tailwind's larger ones, plain `rounded` (4px) and
             arbitrary values; circles and pills (rounded-full) are allowed
  purple     a saturated purple, by hue
  emoji      an emoji

src/design-system/focus/ is exempt from gradient, shadow and 3d: ADR-0042 puts the TV focus language there, and only
there. A line, or one of the three before it, may carry `design-lint: <rule> <why>` to allow it with a reason; the
reason is required.

Usage:  python tools/design-lint/lint.py            (exit 1 on any finding)
        python tools/design-lint/lint.py --selftest  (every rule must fire on its bad example and not on its good one)
"""

from __future__ import annotations

import colorsys
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "src"
FOCUS = SRC / "design-system" / "focus"
SUFFIXES = {".ts", ".tsx", ".css"}

PALETTE = (
    "slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|"
    "purple|fuchsia|pink|rose"
)
SIDES = r"(?:-(?:t|b|l|r|tl|tr|bl|br|s|e|ss|se|es|ee))?"

RULES: dict[str, re.Pattern[str]] = {
    "gradient": re.compile(r"linear-gradient\(|radial-gradient\(|conic-gradient\(|\bbg-gradient-to-[a-z]+"),
    "shadow": re.compile(r"box-shadow\s*:|\bshadow-(?:sm|md|lg|xl|2xl|inner|\[)|drop-shadow"),
    "3d": re.compile(r"\bperspective\b|rotate[XY]\(|translate3d\(|rotate3d\(|preserve-3d|\brotate-[xy]-"),
    "palette": re.compile(
        rf"\b(?:bg|text|border|from|to|via|fill|stroke|ring|outline|decoration)-(?:{PALETTE})-\d{{2,3}}\b"
    ),
    # Larger than the design's, on any side; arbitrary values; plain `rounded` (4px), which in_classes() confines to a
    # quoted class list so a prop named `rounded` is not a radius.
    "radius": re.compile(
        rf"\brounded{SIDES}-(?:md|lg|xl|2xl|3xl)\b|\brounded{SIDES}-\[[^\]]+\]|\brounded(?![-\w\[])"
    ),
    "emoji": re.compile("[\U0001f000-\U0001faff]"),
}
# The rules src/design-system/focus/ is exempt from.
EXEMPT = {"gradient", "shadow", "3d"}
HEX = re.compile(r"#([0-9a-fA-F]{6})\b")
MARK = re.compile(r"design-lint:\s*(\w+)\s+\S")


def purple(hex6: str) -> bool:
    """A saturated purple: hue between 255 and 300 degrees, HLS saturation at least 0.35, not near black or white."""
    r, g, b = (int(hex6[i : i + 2], 16) / 255 for i in (0, 2, 4))
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    return 255 <= h * 360 <= 300 and s >= 0.35 and 0.12 <= l <= 0.9


def in_classes(line: str, at: int) -> bool:
    """Whether position `at` is inside a quoted string on this line (an odd number of quotes before it)."""
    before = line[:at]
    return any(before.count(q) % 2 == 1 for q in ('"', "'", "`"))


def findings(path: Path, text: str) -> list[tuple[int, str, str]]:
    """(line, rule, what) for each finding in one file's text."""
    out: list[tuple[int, str, str]] = []
    lines = text.splitlines()
    focus = FOCUS in path.parents
    for i, line in enumerate(lines):
        # A comment names banned things to say they are banned; only code is checked.
        if line.lstrip().startswith(("*", "//", "/*")):
            continue
        marked = {m.group(1) for j in range(max(0, i - 3), i + 1) for m in MARK.finditer(lines[j])}
        for rule, pattern in RULES.items():
            if (focus and rule in EXEMPT) or rule in marked:
                continue
            for m in pattern.finditer(line):
                hit = m.group(0)
                if rule == "radius" and hit == "rounded" and not in_classes(line, m.start()):
                    continue
                out.append((i + 1, rule, hit))
        if "purple" not in marked:
            for m in HEX.finditer(line):
                if purple(m.group(1)):
                    out.append((i + 1, "purple", m.group(0)))
    return out


def files() -> list[Path]:
    return sorted(
        p for p in SRC.rglob("*") if p.suffix in SUFFIXES and ".test." not in p.name and "node_modules" not in p.parts
    )


SELFTEST: dict[str, tuple[str, str]] = {
    # rule: (lines it must flag, lines it must not)
    "gradient": (
        '<span className="bg-gradient-to-b from-void/70" />',
        "// design-lint: gradient a scrim over artwork\nbackground: linear-gradient(red, blue);",
    ),
    "shadow": ('<div className="shadow-lg" />', '<div className="border-line" />\n// never a shadow (9.0)'),
    "3d": ("transform: perspective(600px) rotateX(4deg);", "transform: translateY(-4px) scale(1.06);"),
    "palette": ('<p className="text-gray-400" />', '<p className="text-ink-faint" />'),
    "radius": (
        '<div className="rounded-md" />\n<p className="p-2 rounded" />',
        '<div className="rounded-sm rounded-full rounded-t-sm" />\nconst rounded = true;',
    ),
    "purple": ("color: #7c3aed;", "color: #553a51;"),
    "emoji": ('label="Play \U0001f3ac"', 'label="Play →"'),
}


def selftest() -> int:
    failed = 0
    fake = SRC / "features" / "selftest.tsx"
    for rule, (bad, good) in SELFTEST.items():
        hit = any(r == rule for _, r, _ in findings(fake, bad))
        clean = not any(r == rule for _, r, _ in findings(fake, good))
        ok = hit and clean
        failed += 0 if ok else 1
        print(f"  {'ok ' if ok else 'FAIL'} {rule:<9} fires on its bad example: {hit}; quiet on its good one: {clean}")
    exempt = not findings(FOCUS / "selftest.css", "box-shadow: 0 0 22px red; transform: perspective(600px) rotateX(4deg);")
    print(f"  {'ok ' if exempt else 'FAIL'} focus/    exempt from shadow and 3d: {exempt}")
    failed += 0 if exempt else 1
    unexplained = bool(findings(fake, "// design-lint: gradient\nbackground: linear-gradient(red, blue);"))
    print(f"  {'ok ' if unexplained else 'FAIL'} a marker without a reason allows nothing: {unexplained}")
    failed += 0 if unexplained else 1
    print(f"design-lint selftest: {'clean' if not failed else f'{failed} failed'}")
    return 1 if failed else 0


def main() -> int:
    if "--selftest" in sys.argv:
        return selftest()
    total = 0
    for path in files():
        for line, rule, hit in findings(path, path.read_text(encoding="utf-8")):
            total += 1
            print(f"{path.relative_to(ROOT).as_posix()}:{line}: [{rule}] {hit}")
    if total:
        print(
            f"\ndesign-lint: {total} finding(s). Use the tokens and the design's two radii; a scrim over artwork says so "
            "with `design-lint: gradient <why>` (SPEC.md 9.0)."
        )
        return 1
    print(f"design-lint: clean - {len(files())} files, SPEC.md 9.0's banned list")
    return 0


if __name__ == "__main__":
    sys.exit(main())
