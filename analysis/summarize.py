#!/usr/bin/env python3
"""Summarise roombench results.csv into markdown tables (medians over repetitions).

Usage: python3 analysis/summarize.py results.csv > analysis/summary.md
Std-lib only.
"""
import csv
import collections
import statistics as st
import sys

path = sys.argv[1] if len(sys.argv) > 1 else "results.csv"
rows = list(csv.DictReader(open(path)))
g = collections.defaultdict(list)
for r in rows:
    g[(r["method"], r["pattern"], r["mode"], r["threads"], r["ws_mib"], r["cache"])].append(r)


def med(k, f):
    return st.median(float(r[f]) for r in g[k]) if k in g else None


def rng(k, f):
    xs = [float(r[f]) for r in g[k]]
    return min(xs), max(xs)


def fmt(x):
    if x is None:
        return "-"
    return f"{x:,.1f}" if x < 100 else f"{x:,.0f}"


WS = ["4", "256", "4096"]
PAT = ["seq", "stride", "rand", "hot"]

print(f"# roombench summary ({len(rows)} rows, {len(g)} conditions)\n")
print(f"Failed verifications (must be 0): {sum(int(r['bad']) for r in rows)}\n")
print(f"Minimum repetitions per condition: {min(len(v) for v in g.values())}\n")

print("## Warm, 1 thread, throughput: ns per lookup (median)\n")
print("| Working set (MiB) | Pattern | proc | mmap | pread |")
print("| --- | --- | --- | --- | --- |")
for ws in WS:
    for p in PAT:
        c = [fmt(med((m, p, "tput", "1", ws, "warm"), "ns_per_op_per_thread")) for m in ("proc", "mmap", "pread")]
        print(f"| {ws} | {p} | {c[0]} | {c[1]} | {c[2]} |")

print("\n## Warm, 1 thread, dependent-chain latency: p50 of batch means, ns\n")
print("| Working set (MiB) | Pattern | proc | mmap | pread |")
print("| --- | --- | --- | --- | --- |")
for ws in WS:
    for p in PAT:
        c = [fmt(med((m, p, "lat", "1", ws, "warm"), "lat_p50_ns")) for m in ("proc", "mmap", "pread")]
        print(f"| {ws} | {p} | {c[0]} | {c[1]} | {c[2]} |")

print("\n## Cold, 1 thread, throughput: ns per lookup (median)\n")
print("| Working set (MiB) | Pattern | mmap | pread |")
print("| --- | --- | --- | --- |")
for ws in WS:
    for p in PAT:
        c = [fmt(med((m, p, "tput", "1", ws, "cold"), "ns_per_op_per_thread")) for m in ("mmap", "pread")]
        print(f"| {ws} | {p} | {c[0]} | {c[1]} |")

print("\n## Thread scaling, warm, random, 256 MiB: million lookups/s in total (median)\n")
print("| Method | 1 thread | 4 threads | Speed-up |")
print("| --- | --- | --- | --- |")
for m in ("proc", "mmap", "pread"):
    a = med((m, "rand", "tput", "1", "256", "warm"), "mops_total")
    b = med((m, "rand", "tput", "4", "256", "warm"), "mops_total")
    print(f"| {m} | {fmt(a)} | {fmt(b)} | {b / a:.1f}x |")

print("\n## Largest run-to-run spread (max/min over repetitions), top 8\n")
spread = []
for k, v in g.items():
    lo, hi = rng(k, "ns_per_op_per_thread")
    if lo > 0:
        spread.append((hi / lo, k))
spread.sort(reverse=True)
print("| Condition (method, pattern, mode, threads, ws MiB, cache) | max/min |")
print("| --- | --- |")
for s, k in spread[:8]:
    print(f"| {', '.join(k)} | {s:.2f} |")
