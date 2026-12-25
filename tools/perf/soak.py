"""A long session of continuous playback, for memory growth (Phase 22, E2: none over four hours).

The release build is started playing a file (`--play`, Explorer's own verb), inside the constrained test configuration
with --tier0, its window minimized through the window API so a test pattern does not sit on the screen for hours
(nothing is clicked or typed). The whole process tree's memory is taken every --every seconds into a CSV. At the end:
the slope of the private working set over the last three hours (a least-squares line, MB per hour) and its growth from
the end of the first hour, which is left out as warm-up (caches filling, the first frames' allocations).

Usage:
    python tools/perf/soak.py --exe target/release/sin-e-phile.exe --data <scratch copy> --clip <long video>
        [--hours 4] [--every 60] [--tier0] [--csv out.csv]
    python tools/perf/soak.py --selftest

Python standard library only (ADR-0012).
"""

import argparse
import ctypes
import ctypes.wintypes as w
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tree_memory  # noqa: E402

SW_SHOWMINNOACTIVE = 7


def slope_per_hour(points: list[tuple[float, float]]) -> float:
    """Least-squares slope of (seconds, MB), in MB per hour."""
    n = len(points)
    if n < 2:
        return 0.0
    mx = sum(t for t, _ in points) / n
    my = sum(m for _, m in points) / n
    den = sum((t - mx) ** 2 for t, _ in points)
    if den == 0:
        return 0.0
    return sum((t - mx) * (m - my) for t, m in points) / den * 3600


def verdict(points: list[tuple[float, float]], warmup_s: float = 3600) -> dict:
    """The last part's slope and growth, the first `warmup_s` left out."""
    after = [(t, m) for t, m in points if t >= warmup_s]
    if len(after) < 2:
        return {"slope_mb_per_h": None, "growth_mb": None, "samples": len(after)}
    return {
        "slope_mb_per_h": slope_per_hour(after),
        "growth_mb": after[-1][1] - after[0][1],
        "samples": len(after),
        "first_mb": after[0][1],
        "last_mb": after[-1][1],
    }


def minimize(pid: int) -> bool:
    """Minimize the top-level windows of `pid` without taking focus."""
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    found = []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(hwnd, _):
        owner = w.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True

    user32.EnumWindows(each, 0)
    for hwnd in found:
        user32.ShowWindow(hwnd, SW_SHOWMINNOACTIVE)
    return bool(found)


def selftest() -> int:
    flat = [(t * 60.0, 170.0) for t in range(240)]
    assert abs(slope_per_hour(flat)) < 1e-9
    rising = [(t * 60.0, 170.0 + t * 0.1) for t in range(240)]  # 6 MB an hour
    assert abs(slope_per_hour(rising) - 6.0) < 1e-6, slope_per_hour(rising)
    v = verdict(rising)
    assert v["samples"] == 180 and abs(v["growth_mb"] - 17.9) < 1e-6, v
    assert verdict([(0.0, 1.0)])["slope_mb_per_h"] is None
    print("soak.py: selftest passed")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--selftest"]:
        return selftest()
    parser = argparse.ArgumentParser(prog="soak.py")
    parser.add_argument("--exe", required=True)
    parser.add_argument("--data", required=True)
    parser.add_argument("--clip", required=True)
    parser.add_argument("--hours", type=float, default=4.0)
    parser.add_argument("--every", type=float, default=60.0)
    parser.add_argument("--tier0", action="store_true")
    parser.add_argument("--csv", default=None)
    opts = parser.parse_args(argv)
    exe = os.path.abspath(opts.exe)
    env = dict(os.environ, SINEPHILE_DATA_DIR=os.path.abspath(opts.data))
    cmd = [exe, "--play", os.path.abspath(opts.clip)]
    if opts.tier0:
        launcher = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tier0", "launch.py")
        cmd = [sys.executable, launcher, "--"] + cmd
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    started = time.time()
    csv = open(opts.csv or "soak.csv", "w", encoding="utf-8")
    csv.write("seconds,private_ws_mb,ws_mb,commit_mb,processes\n")
    points: list[tuple[float, float]] = []
    app = None
    minimized = False
    try:
        while time.time() - started < opts.hours * 3600:
            time.sleep(opts.every if minimized else 5)
            if app is None:
                for pid, name in tree_memory.tree(proc.pid, tree_memory.processes()):
                    if name.lower() == os.path.basename(exe).lower():
                        app = pid
            if app is None:
                continue
            if not minimized and time.time() - started > 20:
                minimized = minimize(app)
            m = tree_memory.measure(app)
            if not m["processes"]:
                print("soak: the app has gone", flush=True)
                break
            t = time.time() - started
            mb = m["private_ws"] / tree_memory.MB
            points.append((t, mb))
            csv.write(
                f"{t:.0f},{mb:.1f},{m['ws'] / tree_memory.MB:.1f},{m['commit'] / tree_memory.MB:.1f},{len(m['processes'])}\n"
            )
            csv.flush()
    finally:
        csv.close()
        subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)
    v = verdict(points)
    where = "inside the constrained test configuration" if opts.tier0 else "unconstrained"
    print(f"soak: {len(points)} samples over {opts.hours:g} h, {where}")
    if v["slope_mb_per_h"] is None:
        print("soak: too short to judge")
        return 1
    print(
        f"  after the first hour: {v['first_mb']:.1f} MB to {v['last_mb']:.1f} MB "
        f"(growth {v['growth_mb']:+.1f} MB), slope {v['slope_mb_per_h']:+.2f} MB an hour over {v['samples']} samples"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
