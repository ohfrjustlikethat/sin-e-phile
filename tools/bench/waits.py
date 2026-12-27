#!/usr/bin/env python3
"""How long a person's own small write waits while a background job writes to the same database.

    python tools/bench/waits.py <copy of a data folder> <command...>
    python tools/bench/waits.py scratch/data target/release/ingest refresh

SQLite has one writer at a time. The job runs on the copy (SINEPHILE_DATA_DIR is set for it) while a row is changed ten
times a second, waiting as the app's own connections do: a look every 2 ms (`crates/persistence/src/db.rs`, `patient`).
The one long wait at the end of an `ingest` command is its VACUUM, which the app never runs; give `--until SECONDS` to
leave out what began after that.

It adds a table and takes it away again, so it refuses the folder the app itself uses. Stdlib only (ADR-0012).
"""

from __future__ import annotations

import os
import pathlib
import sqlite3
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
APP_DATA = [ROOT / "data", ROOT / "target" / "release" / "data", ROOT / "target" / "debug" / "data"]


def patiently(db: sqlite3.Connection, statement: str) -> None:
    while True:
        try:
            db.execute(statement)
            return
        except sqlite3.OperationalError as error:
            if "locked" not in str(error):
                raise
            time.sleep(0.002)


def main(args: list[str]) -> int:
    until = float("inf")
    if args[:1] == ["--until"]:
        until, args = float(args[1]), args[2:]
    if len(args) < 2:
        print(__doc__)
        return 2
    folder = pathlib.Path(args[0]).resolve()
    if folder in [path.resolve() for path in APP_DATA]:
        print(f"{folder} is the app's own: give a copy of it")
        return 2
    command = [str(pathlib.Path(args[1]).resolve()), *args[2:]]

    db = sqlite3.connect(folder / "sinephile.db", timeout=0, isolation_level=None)
    db.execute("PRAGMA synchronous = NORMAL")
    db.execute("CREATE TABLE IF NOT EXISTS bench_waits (n INTEGER)")
    db.execute("INSERT INTO bench_waits VALUES (0)")
    waits: list[tuple[float, float]] = []
    with open(folder / "waits.out", "w", encoding="utf-8") as out:
        job = subprocess.Popen(
            command,
            stdout=out,
            stderr=subprocess.STDOUT,
            env=dict(os.environ, SINEPHILE_DATA_DIR=str(folder)),
        )
        started = time.monotonic()
        while job.poll() is None:
            asked = time.monotonic()
            patiently(db, "UPDATE bench_waits SET n = n + 1")
            waits.append((time.monotonic() - asked, asked - started))
            time.sleep(0.1)
    patiently(db, "DROP TABLE bench_waits")
    db.close()

    took = sorted(wait for wait, asked in waits if asked < until)
    if not took:
        print(f"the job ended at once (exit {job.returncode}): see {folder / 'waits.out'}")
        return 1
    print(
        f"job {time.monotonic() - started:.0f} s, exit {job.returncode}; {len(took)} writes: "
        f"median {took[len(took) // 2]:.3f} s, p95 {took[int(len(took) * 0.95)]:.3f} s, worst {took[-1]:.2f} s"
    )
    longest = sorted(((w, a) for w, a in waits if a < until), reverse=True)[:5]
    print("longest: " + ", ".join(f"{wait:.2f} s at {asked:.0f} s" for wait, asked in longest))
    return job.returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
