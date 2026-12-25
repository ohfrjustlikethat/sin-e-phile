"""Memory over a whole process tree (ADR-0044, Phase 22 E3): the app and everything under it, WebView2's processes
included, which is what a person's machine actually gives the app.

For each process: its private working set (what Task Manager shows as "Memory": pages in RAM that belong to it
alone), its working set, and its private commit. The tree is the given process and every process descended from it,
found by parent id in one snapshot.

Usage:
    python tools/perf/tree_memory.py <pid> [--watch SECONDS] [--json]
    python tools/perf/tree_memory.py --selftest

Python standard library only (ADR-0012).
"""

import ctypes
import ctypes.wintypes as w
import json
import sys
import time

TH32CS_SNAPPROCESS = 0x00000002
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
PROCESS_VM_READ = 0x0010
MB = 1024 * 1024


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", w.DWORD),
        ("cntUsage", w.DWORD),
        ("th32ProcessID", w.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t),
        ("th32ModuleID", w.DWORD),
        ("cntThreads", w.DWORD),
        ("th32ParentProcessID", w.DWORD),
        ("pcPriClassBase", ctypes.c_long),
        ("dwFlags", w.DWORD),
        ("szExeFile", ctypes.c_wchar * 260),
    ]


class PROCESS_MEMORY_COUNTERS_EX2(ctypes.Structure):
    _fields_ = [
        ("cb", w.DWORD),
        ("PageFaultCount", w.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
        ("PrivateUsage", ctypes.c_size_t),
        ("PrivateWorkingSetSize", ctypes.c_size_t),
        ("SharedCommitUsage", ctypes.c_ulonglong),
    ]


def processes() -> list[tuple[int, int, str]]:
    """(pid, parent pid, exe name) for every process, from one snapshot."""
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.CreateToolhelp32Snapshot.restype = w.HANDLE
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    out = []
    entry = PROCESSENTRY32W()
    entry.dwSize = ctypes.sizeof(entry)
    ok = k32.Process32FirstW(w.HANDLE(snap), ctypes.byref(entry))
    while ok:
        out.append((entry.th32ProcessID, entry.th32ParentProcessID, entry.szExeFile))
        ok = k32.Process32NextW(w.HANDLE(snap), ctypes.byref(entry))
    k32.CloseHandle(w.HANDLE(snap))
    return out


def tree(root: int, procs: list[tuple[int, int, str]]) -> list[tuple[int, str]]:
    """The root and every process descended from it (a reused parent id cannot pull in strangers: a child must have
    started after a process already in the tree, which a snapshot's order by creation gives)."""
    wanted = {root}
    names = {pid: name for pid, _, name in procs}
    changed = True
    while changed:
        changed = False
        for pid, parent, _ in procs:
            if parent in wanted and pid not in wanted and pid != parent:
                wanted.add(pid)
                changed = True
    return [(pid, names.get(pid, "?")) for pid in sorted(wanted) if pid in names]


def memory(pid: int) -> tuple[int, int, int] | None:
    """(private working set, working set, private commit) in bytes, or None if the process cannot be read."""
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.OpenProcess.restype = w.HANDLE
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    handle = k32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, False, pid)
    if not handle:
        handle = k32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not handle:
        return None
    counters = PROCESS_MEMORY_COUNTERS_EX2()
    counters.cb = ctypes.sizeof(counters)
    ok = psapi.GetProcessMemoryInfo(w.HANDLE(handle), ctypes.byref(counters), counters.cb)
    k32.CloseHandle(w.HANDLE(handle))
    if not ok:
        return None
    return counters.PrivateWorkingSetSize, counters.WorkingSetSize, counters.PrivateUsage


def measure(root: int) -> dict:
    rows = []
    for pid, name in tree(root, processes()):
        m = memory(pid)
        if m is not None:
            rows.append({"pid": pid, "name": name, "private_ws": m[0], "ws": m[1], "commit": m[2]})
    return {
        "processes": rows,
        "private_ws": sum(r["private_ws"] for r in rows),
        "ws": sum(r["ws"] for r in rows),
        "commit": sum(r["commit"] for r in rows),
    }


def report(m: dict) -> str:
    lines = [f"{'pid':>7}  {'private ws':>11}  {'ws':>9}  {'commit':>9}  name"]
    for r in sorted(m["processes"], key=lambda r: -r["private_ws"]):
        lines.append(
            f"{r['pid']:>7}  {r['private_ws'] / MB:>8.1f} MB  {r['ws'] / MB:>6.1f} MB  {r['commit'] / MB:>6.1f} MB  {r['name']}"
        )
    lines.append(
        f"{'tree':>7}  {m['private_ws'] / MB:>8.1f} MB  {m['ws'] / MB:>6.1f} MB  {m['commit'] / MB:>6.1f} MB  "
        f"({len(m['processes'])} processes; private working set is Task Manager's \"Memory\")"
    )
    return "\n".join(lines)


def selftest() -> int:
    # A tree by parent ids, a stranger whose parent died left out.
    procs = [(1, 0, "system"), (10, 1, "app.exe"), (11, 10, "msedgewebview2.exe"), (12, 11, "msedgewebview2.exe"),
             (20, 1, "other.exe"), (21, 20, "child.exe")]
    assert [p for p, _ in tree(10, procs)] == [10, 11, 12], tree(10, procs)
    assert [p for p, _ in tree(20, procs)] == [20, 21]
    # This process can measure itself, and its private working set is below its working set.
    m = measure(__import__("os").getpid())
    assert m["processes"] and 0 < m["private_ws"] <= m["ws"], m
    print("tree_memory.py: selftest passed")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--selftest"]:
        return selftest()
    if not argv or not argv[0].isdigit():
        print(__doc__)
        return 2
    root = int(argv[0])
    as_json = "--json" in argv
    watch = float(argv[argv.index("--watch") + 1]) if "--watch" in argv else None
    while True:
        m = measure(root)
        if not m["processes"]:
            print(f"tree_memory: no process {root}")
            return 1
        print(json.dumps(m) if as_json else report(m), flush=True)
        if watch is None:
            return 0
        time.sleep(watch)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
