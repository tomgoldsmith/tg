#!/usr/bin/env python3
"""Pace report for a tg graph: where the time went.

    pace.py <tg binary> <graph> [--log]

Reads the orchestrator's pace notes, which start with "pace: dispatched",
"pace: review" or "pace: done", plus each task's created_at and deps, and prints:

  - wall clock, from the first task created to the last pace event
  - peak and average number of tasks in flight
  - idle time: minutes with ready work but nothing in flight
  - per task: waited (ready -> dispatched), worked (dispatched -> review),
    reviewed (review -> done)
  - the slowest waits, which are the first place to look

With --log, also appends a one-line JSON summary to
${XDG_STATE_HOME:-~/.local/state}/tg-orchestrate/pace.jsonl, so runs can be
compared over time.
"""

import json
import os
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path


def ts(s):
    return datetime.fromisoformat(s.replace("Z", "+00:00"))


def mins(a, b):
    return None if a is None or b is None else round((b - a).total_seconds() / 60, 1)


def fmt(m):
    return "-" if m is None else f"{m:g}m"


def main():
    args = [a for a in sys.argv[1:] if a != "--log"]
    if len(args) != 2:
        print(__doc__)
        sys.exit(2)
    tg, graph = args
    out = subprocess.run([tg, "--graph", graph, "--json", "list"], capture_output=True, text=True)
    if out.returncode != 0:
        sys.exit(out.stderr.strip() or "tg list failed")
    tasks = {t["id"]: t for t in json.loads(out.stdout)}

    ev = {}
    for tid, t in tasks.items():
        e = {"created": ts(t["created_at"])}
        for n in t.get("notes", []):
            text = n["text"].lower()
            for kind in ("dispatched", "review", "done"):
                # first dispatch, latest review and done: fix rounds move them on
                if text.startswith(f"pace: {kind}"):
                    if kind == "dispatched":
                        e.setdefault(kind, ts(n["at"]))
                    else:
                        e[kind] = ts(n["at"])
        ev[tid] = e

    def ready_at(tid, seen=()):
        t, e = tasks[tid], ev[tid]
        times = [e["created"]]
        for d in t.get("deps", []):
            if d in ev and d not in seen:
                times.append(ev[d].get("done") or ready_at(d, seen + (tid,)))
        return max(times)

    rows, spans = [], []
    for tid, t in tasks.items():
        e = ev[tid]
        if "dispatched" not in e:
            continue
        r = ready_at(tid)
        end = e.get("done") or e.get("review")
        rows.append((tid, t["title"][:48], mins(r, e["dispatched"]),
                     mins(e["dispatched"], e.get("review")), mins(e.get("review"), e.get("done"))))
        spans.append((e["dispatched"], end or datetime.now(timezone.utc), r))

    if not rows:
        print("No pace notes yet. The orchestrator writes `pace: dispatched|review|done` notes.")
        return

    start = min(e["created"] for e in ev.values())
    stamps = [x for e in ev.values() for k, x in e.items() if k != "created"]
    end = max(stamps)
    wall = mins(start, end)

    # Minute by minute: how many tasks in flight, and was ready work left waiting?
    peak = busy = idle = steps = 0
    t = start
    while t <= end:
        flying = sum(1 for d, f, _ in spans if d <= t < f)
        waiting = sum(1 for d, f, r in spans if r <= t < d)
        peak, busy, steps = max(peak, flying), busy + flying, steps + 1
        idle += 1 if flying == 0 and waiting else 0
        t = t.fromtimestamp(t.timestamp() + 60, timezone.utc)

    print(f"Graph {graph}: {len(rows)} tasks dispatched, wall clock {fmt(wall)}")
    print(f"In flight: peak {peak}, average {busy / max(steps, 1):.1f}")
    print(f"Idle with ready work waiting: {idle}m")
    print()
    print(f"{'task':<8} {'waited':>7} {'worked':>7} {'review':>7}  title")
    for tid, title, w, k, rv in sorted(rows):
        print(f"{tid:<8} {fmt(w):>7} {fmt(k):>7} {fmt(rv):>7}  {title}")
    slow = sorted((r for r in rows if r[2]), key=lambda r: -r[2])[:3]
    if slow:
        print("\nLongest waits before dispatch: " + ", ".join(f"{r[0]} {fmt(r[2])}" for r in slow))

    if "--log" in sys.argv:
        log = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "tg-orchestrate/pace.jsonl"
        log.parent.mkdir(parents=True, exist_ok=True)
        with log.open("a") as f:
            f.write(json.dumps({
                "graph": graph, "at": end.isoformat(), "tasks": len(rows), "wall_min": wall,
                "peak": peak, "avg_in_flight": round(busy / max(steps, 1), 1), "idle_min": idle,
                "avg_wait_min": round(sum(r[2] or 0 for r in rows) / len(rows), 1),
                "avg_review_min": round(sum(r[4] or 0 for r in rows) / len(rows), 1),
            }) + "\n")
        print(f"\nLogged to {log}")


if __name__ == "__main__":
    main()
