#!/usr/bin/env python3
"""Run the same sheets through several engines and compare.

    bench/gen.py /tmp/sheets
    cargo build --release -p ez-calc-engine --example stress
    (cd blood && blood build bench.main -o dist/bench)
    bench/run.py /tmp/sheets rust=target/release/examples/stress "blood=blood/dist/bench stress"

Engines take turns, ROUNDS times each, and the best time counts. Every engine must produce the
same results (kind and text of every line, before and after the edits), or the sheet is marked.
Each process may use MEMORY bytes of address space; the largest sheets are meant to hit that.
"""
import os
import resource
import shlex
import subprocess
import sys

ROUNDS = int(os.environ.get("ROUNDS", 3))
RUNS = os.environ.get("RUNS", "3")
MEMORY = int(os.environ.get("MEMORY", 8_000_000_000))
TIMES = ["full_us", "edit_first_us", "edit_last_us", "unchanged_us"]
HASHES = ["hash", "hash_first", "hash_last"]


def run(cmd, sheet):
    limit = lambda: resource.setrlimit(resource.RLIMIT_AS, (MEMORY, MEMORY))
    p = subprocess.run(shlex.split(cmd) + [sheet, RUNS], capture_output=True, text=True, preexec_fn=limit)
    if p.returncode != 0:
        err = p.stderr
        if "memory" in err:
            return "out of memory"
        return "stack overflow" if "overflow" in err else f"exit {p.returncode}"
    return dict(kv.split("=") for kv in p.stdout.split())


def show(us):
    return f"{us / 1000:.0f} ms" if us >= 100_000 else f"{us / 1000:.1f} ms" if us >= 1000 else f"{us} µs"


def main():
    sheets, engines = sys.argv[1], dict(a.split("=", 1) for a in sys.argv[2:])
    names = sorted(os.listdir(sheets), key=lambda n: (n.split("-")[0], int(n.split("-")[1].split(".")[0])))
    print("| sheet | engine | from scratch | edit line 1 | edit last line | unchanged | peak memory | same results |")
    print("|---|---|--:|--:|--:|--:|--:|---|")
    for name in names:
        results = {e: [] for e in engines}
        for _ in range(ROUNDS):
            for e, cmd in engines.items():
                if not (results[e] and isinstance(results[e][0], str)):
                    results[e].append(run(cmd, os.path.join(sheets, name)))
        reference = None
        for e, rs in results.items():
            label = name.removesuffix(".calc")
            if isinstance(rs[0], str):
                print(f"| {label} | {e} | {rs[0]} | | | | | |")
                continue
            times = [show(min(int(r[t]) for r in rs)) for t in TIMES]
            memory = min(int(r["rss_full_kb"]) for r in rs) / 1024
            hashes = [rs[0][h] for h in HASHES]
            reference = reference or hashes
            same = "yes" if hashes == reference else "**NO**"
            print(f"| {label} | {e} | {' | '.join(times)} | {memory:.0f} MB | {same} |", flush=True)


if __name__ == "__main__":
    main()
