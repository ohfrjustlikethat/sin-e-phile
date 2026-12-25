"""Cold start, Home and idle memory over several launches of the release build (Phase 22, 22.1; ADR-0061).

Each launch: the app is started (inside the constrained test configuration with --tier0), its log is read for
`cold_start_ms` (the first painted frame) and `home_interactive_ms` (Home's rails on screen with their titles, §2.3's
"interactive home screen"), it is left to settle, then the whole process tree's memory is taken
(tools/perf/tree_memory.py: private working set, WebView2 included) and the tree is stopped by its process id.
Nothing is clicked or typed: the window opens and closes on its own.

Usage:
    python tools/perf/launches.py --exe target/release/sin-e-phile.exe --data <scratch data dir>
        [--runs 5] [--settle 60] [--tier0] [--slow N]

The data folder must be a scratch copy: the app opens it as its own. Python standard library only (ADR-0012).
"""

import argparse
import os
import re
import statistics
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tree_memory  # noqa: E402

COLD = re.compile(r"cold_start_ms=(\d+)")
HOME = re.compile(r"home_interactive_ms=(\d+)")


def logs(exe: str, data: str) -> list[str]:
    dirs = [os.path.join(os.path.dirname(exe), "data", "logs"), os.path.join(data, "logs")]
    out = []
    for d in dirs:
        if os.path.isdir(d):
            out += [os.path.join(d, f) for f in os.listdir(d) if f.startswith("sin-e-phile.log")]
    return out


def sizes(paths: list[str]) -> dict[str, int]:
    return {p: os.path.getsize(p) for p in paths}


def new_text(exe: str, data: str, before: dict[str, int]) -> str:
    text = ""
    for p in logs(exe, data):
        with open(p, "rb") as f:
            f.seek(before.get(p, 0))
            text += f.read().decode("utf-8", "replace")
    return text


def app_pid(launched: int, exe_name: str) -> int | None:
    """The app's own process: the launched one, or (under the launcher) its child of that name."""
    procs = tree_memory.processes()
    for pid, name in tree_memory.tree(launched, procs):
        if name.lower() == exe_name.lower():
            return pid
    return None


def one(exe: str, data: str, settle: float, tier0: bool, slow: int | None) -> dict:
    exe = os.path.abspath(exe)
    env = dict(os.environ, SINEPHILE_DATA_DIR=os.path.abspath(data))
    cmd = [exe]
    if tier0:
        launcher = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tier0", "launch.py")
        cmd = [sys.executable, launcher] + (["--slow", str(slow)] if slow else []) + ["--", exe]
    before = sizes(logs(exe, data))
    started = time.time()
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    cold = home = None
    while time.time() - started < 90 and (cold is None or home is None):
        time.sleep(0.25)
        text = new_text(exe, data, before)
        cold = cold or (int(m.group(1)) if (m := COLD.search(text)) else None)
        home = home or (int(m.group(1)) if (m := HOME.search(text)) else None)
    time.sleep(settle)
    pid = app_pid(proc.pid, os.path.basename(exe))
    mem = tree_memory.measure(pid) if pid else None
    subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)
    proc.wait(timeout=30)
    return {
        "cold_ms": cold,
        "home_ms": home,
        "private_ws_mb": mem["private_ws"] / tree_memory.MB if mem else None,
        "ws_mb": mem["ws"] / tree_memory.MB if mem else None,
        "processes": len(mem["processes"]) if mem else 0,
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="launches.py")
    parser.add_argument("--exe", required=True)
    parser.add_argument("--data", required=True)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--settle", type=float, default=60)
    parser.add_argument("--tier0", action="store_true")
    parser.add_argument("--slow", type=int, default=None)
    opts = parser.parse_args(argv)
    where = "inside the constrained test configuration (ADR-0061)" if opts.tier0 else "unconstrained"
    print(f"launches: {opts.runs} of {opts.exe}, {where}, memory taken {opts.settle:g} s after Home", flush=True)
    results = []
    for i in range(opts.runs):
        r = one(opts.exe, opts.data, opts.settle, opts.tier0, opts.slow)
        results.append(r)
        print(
            f"  run {i + 1}: first frame {r['cold_ms']} ms, Home interactive {r['home_ms']} ms, "
            f"idle private working set {r['private_ws_mb'] and round(r['private_ws_mb'], 1)} MB "
            f"(working set {r['ws_mb'] and round(r['ws_mb'], 1)} MB, {r['processes']} processes)",
            flush=True,
        )
        time.sleep(3)

    def summary(key: str) -> str:
        vals = [r[key] for r in results if r[key] is not None]
        if not vals:
            return "none"
        return f"median {statistics.median(vals):.0f}, worst {max(vals):.0f} ({len(vals)} of {len(results)})"

    print(f"  first frame ms: {summary('cold_ms')}")
    print(f"  Home interactive ms: {summary('home_ms')}")
    print(f"  idle private working set MB: {summary('private_ws_mb')}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
