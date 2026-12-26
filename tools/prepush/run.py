"""Run CLAUDE.md's whole pre-push list, each check's result on its own line, and push only if every one passes.

Phase 22 lessons in code: a push once went out with three checks failing because it was sent whatever they said, and a
full run was once killed for memory (24 compilers at once on a machine with ~8 GB of commit headroom). So: every check
runs, the push happens only when all pass, and Cargo builds with 8 jobs unless CARGO_BUILD_JOBS says otherwise.

Usage:
    python tools/prepush/run.py                  # every check; nothing pushed
    python tools/prepush/run.py --push [refs]    # every check, then `git push origin [refs]` only if all pass
    python tools/prepush/run.py --selftest

Checks that do not depend on each other run side by side (`STAGES`); the two that time frames run alone, last, because
another program at work would change what they measure. Any other option is refused: `--force` would reach git.

Each check's output goes to `<temp>/sinephile-prepush/<name>.log`; a FAIL line names the log. Stdlib only (ADR-0012).
"""

import glob
import os
import subprocess
import sys
import tempfile
import threading
import time

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
LOGS = os.path.join(tempfile.gettempdir(), "sinephile-prepush")
PATIENCE = 30.0  # minutes for one check; the longest takes ten. One that was stuck was once waited for without end.


def gitleaks() -> list[str] | None:
    local = os.environ.get("LOCALAPPDATA", "")
    found = sorted(glob.glob(os.path.join(local, "Microsoft", "WinGet", "Packages", "Gitleaks.Gitleaks_*", "gitleaks.exe")))
    return [found[-1], "detect", "--source", ".", "--redact", "--no-banner", "--exit-code", "1"] if found else None


def checks() -> list[tuple[str, list[str] | str]]:
    """(name, command): a list runs directly, a string through the shell (for `>` and `&&`)."""
    py = sys.executable
    bench = os.path.join(LOGS, "bench.json")
    leaks = gitleaks()
    return [
        ("fmt", ["cargo", "fmt", "--all", "--check"]),
        ("clippy", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
        ("cargotest", ["cargo", "test", "--workspace"]),
        ("lint", "npm run lint"),
        ("vitest", "npm test"),
        ("build", "npm run build"),
        ("controller", ["node", "tools/uiaudit/controller.mjs"]),
        ("home", ["node", "tools/uiaudit/home.mjs"]),
        ("designlint", f'"{py}" tools/design-lint/lint.py --selftest && "{py}" tools/design-lint/lint.py'),
        ("bench", f'cargo run -q -p bench > "{bench}" && "{py}" tools/bench/compare.py --selftest && '
                  f'"{py}" tools/bench/compare.py "{bench}" --frontend dist'),
        ("auditui", "npm run audit:ui"),
        ("buildstate", [py, "tools/state/build_state.py", "--check"]),
        ("statecheck", [py, "tools/statecheck/check.py"]),  # the hook asks it too, but only once all the rest has run
        ("guard", [py, "tools/guard/guard.py", "--staged"]),
        ("secretscan", [py, "tools/guard/secretscan.py", "--tree"]),
        ("gitleaks", leaks if leaks else "echo gitleaks is not installed (winget install Gitleaks.Gitleaks) && exit 1"),
    ]


# What may run at the same time: each stage starts when the one before has ended, and holds lanes, each a list of checks
# run in order. Cargo's checks share one lane (they share its lock), and the page is driven only once it is built.
STAGES = [
    [["fmt", "clippy", "cargotest"], ["lint", "vitest", "build", "designlint"], ["buildstate", "statecheck", "guard", "secretscan", "gitleaks"]],
    [["controller"], ["bench"]],  # bench counts allocations and bytes, not time
    [["home", "auditui"]],
]


def run_stages(selected: list[tuple[str, list[str] | str]]) -> list[str]:
    """Run every check, side by side where STAGES says so; return the names that failed."""
    by_name = dict(selected)
    failed: list[str] = []
    for stage in STAGES:
        lanes = [
            threading.Thread(target=lambda lane=lane: failed.extend(run_all([(n, by_name[n]) for n in lane])))
            for lane in stage
        ]
        for lane in lanes:
            lane.start()
        for lane in lanes:
            lane.join()
    return failed


def run_one(cmd: list[str] | str, env: dict[str, str], out, minutes: float) -> int | None:
    """Its exit code, or None if it was stopped, with everything it had started, for taking longer than `minutes`."""
    check = subprocess.Popen(cmd, cwd=ROOT, env=env, stdout=out, stderr=subprocess.STDOUT, shell=isinstance(cmd, str))
    try:
        return check.wait(minutes * 60)
    except subprocess.TimeoutExpired:
        # The test that is stuck is a grandchild: killing Cargo alone would leave it running.
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(check.pid)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        check.wait()
        return None


def run_all(selected: list[tuple[str, list[str] | str]], minutes: float = PATIENCE) -> list[str]:
    """Run each check in turn; return the names that failed."""
    os.makedirs(LOGS, exist_ok=True)
    env = dict(os.environ)
    env.setdefault("CARGO_BUILD_JOBS", "8")
    env.setdefault("VITEST_MAX_WORKERS", "6")  # beside eight compilers, and the memory they need
    failed = []
    for name, cmd in selected:
        log = os.path.join(LOGS, f"{name}.log")
        with open(log, "w", encoding="utf-8", errors="replace") as out:
            code = run_one(cmd, env, out, minutes)
        if code == 0:
            print(f"PASS {name}", flush=True)
        else:
            stuck = f"stopped after {minutes:g} minutes; " if code is None else ""
            print(f"FAIL {name}  ({stuck}{log})", flush=True)
            failed.append(name)
    return failed


def selftest() -> int:
    names = [n for n, _ in checks()]
    assert len(names) == 16 and len(set(names)) == 16, names
    assert names[0] == "fmt" and "gitleaks" in names and "bench" in names
    staged = [n for stage in STAGES for lane in stage for n in lane]
    assert sorted(staged) == sorted(names), "every check is in exactly one lane"
    assert staged.index("build") < staged.index("controller"), "the page is built before it is driven"
    assert main(["--push", "--force", "main"]) == 2, "an option meant for git is refused"
    py = sys.executable
    failed = run_all([("ok", [py, "-c", "pass"]), ("bad", [py, "-c", "raise SystemExit(3)"])])
    assert failed == ["bad"], failed
    # Stuck two processes down, as a test under Cargo is: both must be gone, or the last would still say so.
    said = os.path.join(LOGS, "stuck.txt")
    open(said, "w").close()
    inner = f"import time; time.sleep(4); open({said!r}, 'w').write('still here')"
    outer = f"import subprocess, sys; subprocess.run([sys.executable, '-c', {inner!r}])"
    assert run_all([("stuck", [py, "-c", outer])], minutes=1 / 60) == ["stuck"]
    time.sleep(5)
    assert os.path.getsize(said) == 0, "what a stopped check had started went on"
    print("prepush: selftest passed")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--selftest"]:
        return selftest()
    push = "--push" in argv
    refs = [a for a in argv if a != "--push"]
    if any(r.startswith(("-", "+")) for r in refs):
        print(f"prepush: only --push and branch or tag names; got {' '.join(refs)}")
        return 2
    failed = run_stages(checks())
    if failed:
        print(f"prepush: {len(failed)} failed ({', '.join(failed)}); NOT pushed")
        return 1
    print(f"prepush: all {len(checks())} passed")
    if push:
        code = subprocess.run(["git", "push", "origin", *refs], cwd=ROOT).returncode
        print("prepush: pushed" if code == 0 else f"prepush: git push exited {code}")
        return code
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
