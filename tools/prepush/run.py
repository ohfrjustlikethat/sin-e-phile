"""Run CLAUDE.md's whole pre-push list, each check's result on its own line, and push only if every one passes.

Phase 22 lessons in code: a push once went out with three checks failing because it was sent whatever they said, and a
full run was once killed for memory (24 compilers at once on a machine with ~8 GB of commit headroom). So: every check
runs, the push happens only when all pass, and Cargo builds with 8 jobs unless CARGO_BUILD_JOBS says otherwise.

Usage:
    python tools/prepush/run.py                  # every check; nothing pushed
    python tools/prepush/run.py --push [refs]    # every check, then `git push origin [refs]` only if all pass
    python tools/prepush/run.py --selftest

Each check's output goes to `<temp>/sinephile-prepush/<name>.log`; a FAIL line names the log. Stdlib only (ADR-0012).
"""

import glob
import os
import subprocess
import sys
import tempfile

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
LOGS = os.path.join(tempfile.gettempdir(), "sinephile-prepush")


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
        ("guard", [py, "tools/guard/guard.py", "--staged"]),
        ("secretscan", [py, "tools/guard/secretscan.py", "--tree"]),
        ("gitleaks", leaks if leaks else "echo gitleaks is not installed (winget install Gitleaks.Gitleaks) && exit 1"),
    ]


def run_all(selected: list[tuple[str, list[str] | str]]) -> list[str]:
    """Run each check; return the names that failed."""
    os.makedirs(LOGS, exist_ok=True)
    env = dict(os.environ)
    env.setdefault("CARGO_BUILD_JOBS", "8")
    failed = []
    for name, cmd in selected:
        log = os.path.join(LOGS, f"{name}.log")
        with open(log, "w", encoding="utf-8", errors="replace") as out:
            code = subprocess.run(cmd, cwd=ROOT, env=env, stdout=out, stderr=subprocess.STDOUT,
                                  shell=isinstance(cmd, str)).returncode
        if code == 0:
            print(f"PASS {name}", flush=True)
        else:
            print(f"FAIL {name}  ({log})", flush=True)
            failed.append(name)
    return failed


def selftest() -> int:
    names = [n for n, _ in checks()]
    assert len(names) == 15 and len(set(names)) == 15, names
    assert names[0] == "fmt" and "gitleaks" in names and "bench" in names
    py = sys.executable
    failed = run_all([("ok", [py, "-c", "pass"]), ("bad", [py, "-c", "raise SystemExit(3)"])])
    assert failed == ["bad"], failed
    print("prepush: selftest passed")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--selftest"]:
        return selftest()
    push = "--push" in argv
    refs = [a for a in argv if a != "--push"]
    failed = run_all(checks())
    if failed:
        print(f"prepush: {len(failed)} failed ({', '.join(failed)}); NOT pushed")
        return 1
    print("prepush: all 15 passed")
    if push:
        code = subprocess.run(["git", "push", "origin", *refs], cwd=ROOT).returncode
        print("prepush: pushed" if code == 0 else f"prepush: git push exited {code}")
        return code
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
