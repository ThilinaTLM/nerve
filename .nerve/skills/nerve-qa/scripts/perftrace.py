"""Summaries of the GPUI client's performance trace (`NERVE_GPUI_PERF=<file>`).

The app (built with `--features perf`, see `nerve_ui::perf`) appends one JSON
record per line: `start`, `draw`, `view`, `task`, `action`, `input`, `tick`,
`load`, `lost`. `t` is milliseconds since the app's `start`. This module turns
a slice of that file into a few lines an agent can read.
"""

from __future__ import annotations

import json
import re
import subprocess
from collections import defaultdict
from pathlib import Path

# Without a refresh interval from the platform, judge frames against 60 Hz.
DEFAULT_BUDGET_MS = 1000 / 60


def read(path: Path, offset: int = 0) -> list[dict]:
    """Records from byte `offset`, limited to the app run that was current
    there (a later `start` record begins a new run and replaces them)."""
    records: list[dict] = []
    with open(path, "rb") as f:
        f.seek(offset)
        for raw in f:
            try:
                rec = json.loads(raw)
            except ValueError:
                continue  # a line still being written
            if rec.get("k") == "start":
                records = []
            records.append(rec)
    return records


def window(records: list[dict], last_s: float | None = None, from_s: float | None = None,
           to_s: float | None = None) -> list[dict]:
    """Records whose `t` lies in a window: the last `last_s` seconds, or
    [`from_s`, `to_s`] seconds since the app started."""
    timed = [r for r in records if "t" in r]
    if not timed:
        return []
    if last_s is not None:
        from_s = max(r["t"] for r in timed) / 1000 - last_s
    lo = (from_s or 0) * 1000
    hi = to_s * 1000 if to_s is not None else float("inf")
    return [r for r in timed if lo <= r["t"] <= hi]


def _pct(values: list[float], q: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, int(len(ordered) * q))]


def _group(rows, key) -> list[dict]:
    groups: dict = defaultdict(lambda: {"n": 0, "total_ms": 0.0, "max_ms": 0.0})
    for row in rows:
        g = groups[key(row)]
        g["n"] += 1
        g["total_ms"] += row["ms"]
        g["max_ms"] = max(g["max_ms"], row["ms"])
    return sorted(({"name": k, **v} for k, v in groups.items()), key=lambda g: -g["total_ms"])


def summarize(records: list[dict], seconds: float | None = None) -> dict:
    """Aggregate a window of records. `seconds` is its wall-clock length; by
    default the span between the first and last record."""
    timed = [r for r in records if "t" in r]
    if seconds is None:
        seconds = (max(r["t"] for r in timed) - min(r["t"] for r in timed)) / 1000 if len(timed) > 1 else 0.0
    seconds = max(seconds, 1e-9)
    by_kind: dict[str, list[dict]] = defaultdict(list)
    for r in timed:
        by_kind[r["k"]].append(r)
    draws = by_kind["draw"]
    draw_ms = [d["ms"] for d in draws]
    late = sum(1 for d in draws if d["ms"] > (d.get("ri") or DEFAULT_BUDGET_MS))
    phase_total = {p: sum(d.get(p, 0) for d in draws) for p in ("rl", "pp", "pt")}
    renders: dict[str, int] = defaultdict(int)
    counters: dict[str, int] = defaultdict(int)
    polls, poll_ms = 0, 0.0
    for tick in by_kind["tick"]:
        for name, n in tick.get("r", {}).items():
            renders[name] += n
        for name, n in tick.get("c", {}).items():
            counters[name] += n
        polls += tick.get("polls", 0)
        poll_ms += tick.get("poll_ms", 0.0)
    work = by_kind["task"] + by_kind["action"] + by_kind["input"]
    busy_ms = sum(draw_ms) + sum(w["ms"] for w in by_kind["task"]) + poll_ms
    return {
        "seconds": round(seconds, 2),
        "draws": len(draws),
        "draws_per_s": round(len(draws) / seconds, 1),
        "late": late,
        "draw_ms": {"p50": _pct(draw_ms, .5), "p95": _pct(draw_ms, .95), "max": max(draw_ms, default=0.0)},
        "phase_share": {p: round(v / sum(phase_total.values()), 2) if sum(phase_total.values()) else 0
                        for p, v in phase_total.items()},
        "invalidations_per_draw": round(sum(d.get("inv", 0) for d in draws) / len(draws), 1) if draws else 0,
        "main_busy": round(min(busy_ms / (seconds * 1000), 1.0), 2),
        "renders": dict(sorted(renders.items(), key=lambda kv: -kv[1])),
        "counters": dict(sorted(counters.items(), key=lambda kv: -kv[1])),
        "slow_views": _group(by_kind["view"], lambda v: f"{v['n']} {v['p']}"),
        "slow_work": _group(work, lambda w: f"{w['k']} {w.get('loc') or w.get('n')}"),
        "small_polls": {"n": polls, "total_ms": round(poll_ms, 1)},
        "loads": by_kind["load"],
        "lost": sum(r.get("n", 0) for r in by_kind["lost"]),
    }


def _top(items: list[str], top: int) -> str:
    shown = "  ".join(items[:top])
    return shown + (f"  (+{len(items) - top} more)" if len(items) > top else "") if items else "none"


def format_summary(s: dict, top: int = 8) -> str:
    d, ph = s["draw_ms"], s["phase_share"]
    lines = [
        f"{s['seconds']} s  draws {s['draws']} ({s['draws_per_s']}/s)  late {s['late']}  "
        f"inv/draw {s['invalidations_per_draw']}  main busy {round(s['main_busy'] * 100)}%",
    ]
    if s["draws"]:
        lines.append(f"draw ms  p50 {d['p50']:.2f}  p95 {d['p95']:.2f}  max {d['max']:.2f}  "
                     f"(layout {round(ph['rl'] * 100)}% prepaint {round(ph['pp'] * 100)}% "
                     f"paint {round(ph['pt'] * 100)}%)")
    per = max(s["draws"], 1)
    lines.append("renders/draw  " + _top([f"{k} {v / per:.2f}" for k, v in s["renders"].items()], top)
                 if s["draws"] else "renders  " + _top([f"{k} {v}" for k, v in s["renders"].items()], top))
    lines.append("counters/s  " + _top([f"{k} {v / s['seconds']:.1f}" for k, v in s["counters"].items()], top))
    fmt = lambda g: f"{g['name']} {g['n']}x sum {g['total_ms']:.0f} max {g['max_ms']:.1f}"  # noqa: E731
    lines.append("slow views (ms)  " + _top([fmt(g) for g in s["slow_views"]], min(top, 5)))
    lines.append("slow work (ms)  " + _top([fmt(g) for g in s["slow_work"]], min(top, 5)))
    for load in s["loads"]:
        parts = " ".join(f"{k[:-3]} {v:.1f}" for k, v in load.items() if k.endswith("_ms"))
        lines.append(f"load {load['ms']:.1f} ms ({parts}; {load.get('events', '?')} events, {load.get('rows', '?')} rows)")
    if s["lost"]:
        lines.append(f"warning: {s['lost']} journal entries lost (flush fell behind); counts are lower bounds")
    return "\n".join(lines)


def timeline(records: list[dict], bucket_s: float, top: int = 2) -> str:
    """One line per bucket, to find the stretch where it got slow."""
    timed = [r for r in records if "t" in r]
    if not timed:
        return "no records"
    start = min(r["t"] for r in timed)
    buckets: dict[int, list[dict]] = defaultdict(list)
    for r in timed:
        buckets[int((r["t"] - start) / (bucket_s * 1000))].append(r)
    lines = []
    for i in range(max(buckets) + 1):
        s = summarize(buckets.get(i, []), bucket_s)
        t0 = start / 1000 + i * bucket_s
        renders = ", ".join(f"{k} {v}" for k, v in list(s["renders"].items())[:top])
        counters = ", ".join(f"{k} {v}" for k, v in list(s["counters"].items())[:top])
        lines.append(f"{t0:7.1f}s  draws {s['draws']:>4}  p95 {s['draw_ms']['p95']:6.2f}  "
                     f"max {s['draw_ms']['max']:6.2f}  late {s['late']:>3}  busy {round(s['main_busy'] * 100):>3}%"
                     + (f"  | {renders}" if renders else "") + (f"  | {counters}" if counters else ""))
    return "\n".join(lines)


def cpu_profile(pid: int, seconds: float, out: Path, top: int = 20, all_threads: bool = False) -> str:
    """Sample a process with Linux `perf`: a per-thread split, then the
    functions with the most self time on the main thread (tid == pid), where
    GPUI renders and the app's logic runs, or on all threads."""
    subprocess.run(["perf", "record", "-e", "cpu-clock", "-F", "999", "-p", str(pid), "-o", str(out), "--", "sleep", str(seconds)],
                   check=True, capture_output=True, timeout=seconds + 60)

    def report(*args: str) -> str:
        return subprocess.run(["perf", "report", "--stdio", "--no-children", "-i", str(out), *args],
                              check=True, capture_output=True, text=True, timeout=300).stdout

    threads = report("--sort", "pid", "--percent-limit", "1")
    symbols = report("--sort", "dso,symbol", "--percent-limit", "0.3", *([] if all_threads else ["--tid", str(pid)]))
    return format_threads(threads, pid) + "\n" + format_cpu(symbols, top, "all threads" if all_threads else "main thread")


def format_threads(report: str, pid: int) -> str:
    parts = []
    for line in report.splitlines():
        fields = line.split()
        if len(fields) == 2 and fields[0].endswith("%") and ":" in fields[1]:
            tid, comm = fields[1].split(":", 1)
            parts.append(f"{'main' if tid == str(pid) else comm + ' ' + tid} {fields[0]}")
    return "threads  " + ("  ".join(parts) if parts else "no samples")


def format_cpu(report: str, top: int = 20, scope: str = "main thread") -> str:
    """Rows of a `perf report --sort dso,symbol`. Code of the app binary is
    shown bare; other libraries are prefixed, and their unresolved addresses
    are summed into one row per library."""
    rows: dict[str, float] = {}
    for line in report.splitlines():
        m = re.match(r"\s*([\d.]+)%\s+(\S+)\s+\[[.k]\]\s+(.*)", line)
        if not m:
            continue
        pct, dso, symbol = float(m.group(1)), m.group(2), re.split(r"\s{2,}", m.group(3).strip())[0]
        if symbol.startswith("0x"):
            symbol = "(no symbols)"
        name = symbol if dso.startswith("nerve-gpui") else f"[{dso.strip('[]')}] {symbol}"
        rows[name] = rows.get(name, 0.0) + pct
    ranked = sorted(rows.items(), key=lambda kv: -kv[1])[:top]
    head = f"top {len(ranked)} functions by self time, {scope}"
    return ("\n".join([head, *(f"{pct:6.2f}%  {name[:160]}" for name, pct in ranked)]) if ranked
            else f"no samples on the {scope} (act while it samples)")
