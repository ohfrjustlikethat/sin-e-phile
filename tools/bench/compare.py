"""Hold the tracked benchmarks to their baseline (Phase 22, E4): any more than 10% above it fails.

Two groups, each compared only when given:
  - the Rust paths' costs, from `cargo run -p bench > bench.json` (allocations and bytes, deterministic: see
    tools/bench/src/main.rs for why time is not what is tracked);
  - the frontend's bytes, read from the built `dist/` (JavaScript, CSS, and the largest script).

A cost more than 10% below its baseline is reported too: a deliberate improvement updates the baseline (--update), so
the gate moves down with the code and the saving cannot quietly be spent again.

Usage:
    python tools/bench/compare.py [bench.json] [--frontend dist] [--update]
    python tools/bench/compare.py --selftest

Python standard library only (ADR-0012).
"""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
BASELINE = os.path.join(HERE, "baseline.json")
ALLOWED = 1.10


def frontend_bytes(dist: str) -> dict[str, int]:
    assets = os.path.join(dist, "assets")
    js = [os.path.getsize(os.path.join(assets, f)) for f in os.listdir(assets) if f.endswith(".js")]
    css = [os.path.getsize(os.path.join(assets, f)) for f in os.listdir(assets) if f.endswith(".css")]
    return {
        "frontend_js_bytes": sum(js),
        "frontend_css_bytes": sum(css),
        "frontend_largest_script_bytes": max(js, default=0),
    }


def compare(baseline: dict[str, int], current: dict[str, int]) -> tuple[list[str], list[str]]:
    """(failures, lines): each tracked cost against its baseline."""
    failures, lines = [], []
    for name in sorted(current):
        now = current[name]
        if name not in baseline:
            lines.append(f"  new        {name}: {now} (no baseline yet: --update records it)")
            continue
        was = baseline[name]
        ratio = now / was if was else (1.0 if now == 0 else float("inf"))
        if ratio > ALLOWED:
            failures.append(name)
            mark = "REGRESSED"
        elif ratio < 1 / ALLOWED:
            mark = "better"
        else:
            mark = "ok"
        lines.append(f"  {mark:<10} {name}: {now} against {was} ({(ratio - 1) * 100:+.1f}%)")
    return failures, lines


def selftest() -> int:
    base = {"a_allocs": 1000, "b_bytes": 200, "c_allocs": 0}
    fails, _ = compare(base, {"a_allocs": 1100, "b_bytes": 200, "c_allocs": 0})
    assert fails == [], fails
    fails, _ = compare(base, {"a_allocs": 1101})
    assert fails == ["a_allocs"], fails
    fails, lines = compare(base, {"b_bytes": 150, "d_allocs": 5})
    assert fails == [] and any("better" in l for l in lines) and any("new" in l for l in lines), lines
    fails, _ = compare(base, {"c_allocs": 1})
    assert fails == ["c_allocs"], "from nothing to something is a regression"
    print("compare.py: selftest passed")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--selftest"]:
        return selftest()
    current: dict[str, int] = {}
    rest = list(argv)
    if "--frontend" in rest:
        i = rest.index("--frontend")
        current.update(frontend_bytes(rest[i + 1]))
        del rest[i : i + 2]
    update = "--update" in rest
    rest = [a for a in rest if a != "--update"]
    for path in rest:
        with open(path, encoding="utf-8-sig") as f:
            current.update(json.load(f))
    if not current:
        print(__doc__)
        return 2
    baseline = json.load(open(BASELINE, encoding="utf-8")) if os.path.exists(BASELINE) else {}
    if update:
        baseline.update(current)
        with open(BASELINE, "w", encoding="utf-8", newline="\n") as f:
            json.dump(dict(sorted(baseline.items())), f, indent=2)
            f.write("\n")
        print(f"compare: baseline updated with {len(current)} costs")
        return 0
    failures, lines = compare(baseline, current)
    print(f"compare: {len(current)} tracked costs against tools/bench/baseline.json (more than 10% above fails)")
    print("\n".join(lines))
    if failures:
        print(f"compare: {len(failures)} regressed: {', '.join(failures)}")
        return 1
    print("compare: within 10% of the baseline")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
