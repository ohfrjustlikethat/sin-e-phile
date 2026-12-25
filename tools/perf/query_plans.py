"""The index audit (Phase 22, 22.3): every SQL statement written in the persistence crate's repositories, asked for its
query plan against a real catalogue, and each full scan of a large table reported.

A statement is a string literal passed to `sqlx::query*`, `query_as`, `query_scalar` (one literal or several joined by
`concat!`). Its `?` and `?N` parameters stay unbound, which `EXPLAIN QUERY PLAN` accepts. Writes are planned too, as
their WHERE is a read. Statements built at run time (`format!`) cannot be read here and are listed as such.

Usage:
    python tools/perf/query_plans.py <a database> [--big 100000]
    python tools/perf/query_plans.py --selftest

The database is opened read-only. Python standard library only (ADR-0012).
"""

import argparse
import os
import re
import sqlite3
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
REPOS = os.path.join(ROOT, "crates", "persistence", "src", "repositories")

CALL = re.compile(r"sqlx::query(?:_as|_scalar)?(?:::<[^>]*>)?\(\s*")
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"', re.S)
# A scan not through an index. A full-text table's `VIRTUAL TABLE INDEX 0:M` (a MATCH) or `0:=` (by rowid) is its own
# index, not a scan.
SCAN = re.compile(r"\bSCAN (\w+)(?! USING (?:COVERING )?INDEX)(?! VIRTUAL TABLE INDEX \d+:(?:=|M))")


def statements(text):
    """(line, sql) for each statement literal in a Rust source; sql None where it is built at run time."""
    out = []
    for m in CALL.finditer(text):
        line = text.count("\n", 0, m.start()) + 1
        rest = text[m.end():]
        if rest.startswith("&format!") or rest.startswith("format!") or rest.startswith("&sql") or rest.startswith("sql"):
            out.append((line, None))
            continue
        if rest.startswith("concat!("):
            body = rest[len("concat!("):]
            end = body.find(")")
            parts = LITERAL.findall(body[:end])
            out.append((line, "".join(p.encode().decode("unicode_escape") for p in parts)))
            continue
        lit = LITERAL.match(rest)
        if lit:
            out.append((line, lit.group(1).encode().decode("unicode_escape")))
        else:
            out.append((line, None))
    return out


def table_sizes(con):
    sizes = {}
    for (name,) in con.execute("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"):
        try:
            sizes[name] = con.execute(f'SELECT count(*) FROM "{name}"').fetchone()[0]
        except sqlite3.Error:
            sizes[name] = 0
    return sizes


def plan(con, sql):
    """The plan's steps, with every parameter NULL (Python's sqlite3 wants a value for each; the plan does not)."""
    try:
        rows = con.execute("EXPLAIN QUERY PLAN " + sql).fetchall()
    except sqlite3.ProgrammingError as e:
        wanted = re.search(r"uses (\d+)", str(e))
        if not wanted:
            raise
        rows = con.execute("EXPLAIN QUERY PLAN " + sql, [None] * int(wanted.group(1))).fetchall()
    return [r[-1] for r in rows]


def audit(db, big):
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    sizes = table_sizes(con)
    planned, dynamic, failed, scans = 0, [], [], []
    for name in sorted(os.listdir(REPOS)):
        if not name.endswith(".rs"):
            continue
        with open(os.path.join(REPOS, name), encoding="utf-8") as f:
            text = f.read()
        for line, sql in statements(text):
            where = f"{name}:{line}"
            if sql is None:
                dynamic.append(where)
                continue
            try:
                steps = plan(con, sql)
            except sqlite3.Error as e:
                failed.append((where, str(e)))
                continue
            planned += 1
            for step in steps:
                m = SCAN.search(step)
                if m and sizes.get(m.group(1), 0) >= big:
                    scans.append((where, m.group(1), sizes[m.group(1)], step, " ".join(sql.split())[:140]))
    return planned, dynamic, failed, scans


def selftest():
    src = '''
        sqlx::query("SELECT a FROM t WHERE id = ?").bind(1);
        sqlx::query_as::<_, (i64,)>(concat!("SELECT a ", "FROM t")).fetch_all(p);
        sqlx::query_scalar(&format!("SELECT {x}"));
    '''
    got = statements(src)
    assert got[0][1] == "SELECT a FROM t WHERE id = ?", got
    assert got[1][1] == "SELECT a FROM t", got
    assert got[2][1] is None, got
    con = sqlite3.connect(":memory:")
    con.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, a TEXT, b TEXT)")
    con.execute("CREATE INDEX t_a ON t(a)")
    assert any(SCAN.search(s) for s in plan(con, "SELECT * FROM t WHERE b = ?")), "a scan is seen"
    assert not any(SCAN.search(s) for s in plan(con, "SELECT * FROM t WHERE a = ?")), "an index is not a scan"
    assert not any(SCAN.search(s) for s in plan(con, "SELECT * FROM t WHERE id = ?")), "the key is not a scan"
    con.execute("CREATE VIRTUAL TABLE f USING fts5(x)")
    assert not any(SCAN.search(s) for s in plan(con, "SELECT rowid FROM f WHERE f MATCH ?")), "a MATCH is not a scan"
    print("query_plans: selftest passed")
    return 0


def main(argv):
    if argv == ["--selftest"]:
        return selftest()
    p = argparse.ArgumentParser(prog="query_plans.py")
    p.add_argument("db")
    p.add_argument("--big", type=int, default=100_000)
    o = p.parse_args(argv)
    planned, dynamic, failed, scans = audit(o.db, o.big)
    print(f"query_plans: {planned} statements planned; {len(dynamic)} built at run time; {len(failed)} not plannable here")
    for where, error in failed:
        print(f"  NOT PLANNED  {where}: {error}")
    print(f"  full scans of tables with {o.big:,}+ rows: {len(scans)}")
    for where, table, rows, step, sql in scans:
        print(f"  SCAN  {where}  {table} ({rows:,} rows)  [{step}]  {sql}")
    print("  built at run time: " + ", ".join(dynamic))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
