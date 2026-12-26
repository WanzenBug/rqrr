#!/usr/bin/env python3
"""Render gungraun summary files as a Markdown comparison table.

Usage: bench-report.py GUNGRAUN_HOME BASE_LABEL HEAD_LABEL [THRESHOLD_PCT]

Reads every summary.json below GUNGRAUN_HOME, written by a run with
`--baseline=base --save-summary=json`, and prints a table of instruction
counts and estimated cycles for the base and head runs.
"""

import json
import sys
from pathlib import Path

MARKER = "<!-- rqrr-bench-report -->"


def metric(metrics, name):
    """Return (head, base) for a Callgrind metric; base is None without a baseline."""
    values = metrics.get(name, {}).get("values", {})
    return values.get("new"), values.get("old")


def pct(head, base):
    if head is None or base is None or base == 0:
        return None
    return (head - base) / base * 100.0


def fmt_count(n):
    return "–" if n is None else f"{n:,}"


def fmt_pct(p, threshold):
    if p is None:
        return "new"
    if abs(p) < 0.005:
        return "0.00%"
    text = f"{p:+.2f}%"
    return f"**{text}**" if abs(p) >= threshold else text


def main():
    if len(sys.argv) not in (4, 5):
        sys.exit(__doc__)
    home = Path(sys.argv[1])
    base_label, head_label = sys.argv[2], sys.argv[3]
    threshold = float(sys.argv[4]) if len(sys.argv) == 5 else 1.0

    rows = []
    for path in sorted(home.rglob("summary.json")):
        data = json.loads(path.read_text())
        if data.get("version") != "7":
            sys.exit(f"{path}: unsupported summary version {data.get('version')}")
        total = data["profiles"][0]["data"]["total"]["metrics"]
        ir_head, ir_base = metric(total, "Ir")
        cyc_head, cyc_base = metric(total, "EstimatedCycles")
        name = f"{data['function_name']}/{data['id']}"
        rows.append((name, ir_base, ir_head, pct(ir_head, ir_base), pct(cyc_head, cyc_base)))

    print(MARKER)
    print("### Benchmark results\n")
    if not rows:
        print("No benchmark results were found.")
        return

    changed = [r for r in rows if r[3] is not None and abs(r[3]) >= threshold]
    better = sum(1 for r in changed if r[3] < 0)
    worse = len(changed) - better
    print(
        f"Callgrind instruction counts for `{head_label}` compared with `{base_label}`. "
        "Both are built and run in the same job, so the machine does not affect them. "
        "Counts still vary by about 0.01% between runs of the same code, "
        "so only larger differences are meaningful."
    )
    print()
    if all(r[1] is None for r in rows):
        print("The base has no benchmark results, so there is nothing to compare yet.")
    elif changed:
        print(
            f"{better} benchmark(s) improved and {worse} regressed by {threshold:g}% or more "
            "in instructions."
        )
    else:
        print(f"No benchmark changed by {threshold:g}% or more in instructions.")
    print()
    print("| Benchmark | Instructions (base) | Instructions (head) | Δ instructions | Δ est. cycles |")
    print("|---|---:|---:|---:|---:|")
    for name, ir_base, ir_head, ir_pct, cyc_pct in rows:
        print(
            f"| `{name}` | {fmt_count(ir_base)} | {fmt_count(ir_head)} "
            f"| {fmt_pct(ir_pct, threshold)} | {fmt_pct(cyc_pct, threshold)} |"
        )
    print()
    print(
        "Estimated cycles weight cache and memory accesses with a fixed model, so they hint at "
        "memory effects but are not run time."
    )


if __name__ == "__main__":
    main()
