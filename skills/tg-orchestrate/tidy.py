#!/usr/bin/env python3
"""Memory check and clean-up for an orchestrator run.

    tidy.py room                    Free memory, memory pressure, and whether there is
                                    room for another engineer (exit 0 yes, 1 no)
    tidy.py room --need <GB>        The same, with a different per-engineer estimate
    tidy.py procs <path>...         Processes still running inside these worktrees
    tidy.py stop <path>...          Stop them: TERM, then KILL after 5 seconds

A finished engineer can leave things running in its worktree: a test watcher, a
dev server, a type checker in watch mode, a background shell. Each holds memory
until it is stopped. `stop` finds every process whose working directory is
inside the given paths and ends it. It never touches this script's own process
tree or anything outside those paths.

Linux reads /proc. Elsewhere `room` prints what it can and `procs` and `stop`
fall back to lsof.
"""

import os
import shutil
import signal
import subprocess
import sys
import time

RESERVE_GB = 3.0     # always leave this much free for the desktop and the orchestrator
ENGINEER_GB = 2.0    # default estimate for one engineer building and testing a large repo
PRESSURE_STOP = 10.0  # % of the last 10 s that tasks stalled waiting for memory


def meminfo():
    try:
        with open("/proc/meminfo") as f:
            kv = {l.split(":")[0]: int(l.split()[1]) for l in f}
        return kv["MemAvailable"] / 1048576, kv["MemTotal"] / 1048576, (kv["SwapTotal"] - kv["SwapFree"]) / 1048576
    except (OSError, KeyError):
        return None, None, None


def pressure():
    try:
        with open("/proc/pressure/memory") as f:
            for line in f:
                if line.startswith("some"):
                    return float(line.split()[1].split("=")[1])
    except OSError:
        pass
    return None


def room(need):
    avail, total, swap = meminfo()
    psi = pressure()
    if avail is None:
        print("Can't read memory on this system: check it by hand before dispatching.")
        return 0
    ok = avail >= need + RESERVE_GB and (psi is None or psi < PRESSURE_STOP)
    print(f"free {avail:.1f} of {total:.0f} GB, swap used {swap:.1f} GB, "
          f"pressure {psi if psi is not None else '?'}%: "
          + (f"room for another engineer (needs {need:g} GB + {RESERVE_GB:g} GB reserve)" if ok
             else f"no room: hold dispatch (needs {need:g} GB + {RESERVE_GB:g} GB reserve, pressure under {PRESSURE_STOP:g}%)"))
    return 0 if ok else 1


def own_tree():
    """This process and its ancestors, so stop never kills its caller."""
    pids, pid = set(), os.getpid()
    while pid > 1:
        pids.add(pid)
        try:
            with open(f"/proc/{pid}/stat") as f:
                pid = int(f.read().rsplit(")", 1)[1].split()[1])
        except OSError:
            break
    return pids


def procs_in(paths):
    roots = [os.path.realpath(p) for p in paths]
    found = []
    if os.path.isdir("/proc"):
        skip = own_tree()
        for d in os.listdir("/proc"):
            if not d.isdigit() or int(d) in skip:
                continue
            try:
                cwd = os.path.realpath(os.readlink(f"/proc/{d}/cwd"))
                with open(f"/proc/{d}/cmdline", "rb") as f:
                    cmd = f.read().replace(b"\0", b" ").decode(errors="replace").strip()
            except OSError:
                continue
            if any(cwd == r or cwd.startswith(r + os.sep) for r in roots):
                found.append((int(d), cwd, cmd))
    elif shutil.which("lsof"):
        for r in roots:
            out = subprocess.run(["lsof", "-a", "-d", "cwd", "-Fpn", "+D", r],
                                 capture_output=True, text=True).stdout
            pid = None
            for line in out.splitlines():
                if line.startswith("p"):
                    pid = int(line[1:])
                elif line.startswith("n") and pid and pid != os.getpid():
                    found.append((pid, line[1:], ""))
    return found


def stop(paths):
    found = procs_in(paths)
    if not found:
        print("nothing running in those worktrees")
        return 0
    for pid, _, _ in found:
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
    time.sleep(5)
    killed = 0
    for pid, _, _ in found:
        try:
            os.kill(pid, 0)
            os.kill(pid, signal.SIGKILL)
            killed += 1
        except ProcessLookupError:
            pass
    print(f"stopped {len(found)} process(es)" + (f", {killed} needed KILL" if killed else ""))
    return 0


def main():
    a = sys.argv[1:]
    if not a:
        print(__doc__)
        return 2
    if a[0] == "room":
        need = float(a[a.index("--need") + 1]) if "--need" in a else ENGINEER_GB
        return room(need)
    if a[0] == "procs" and a[1:]:
        for pid, cwd, cmd in procs_in(a[1:]):
            print(f"{pid}\t{cwd}\t{cmd[:120]}")
        return 0
    if a[0] == "stop" and a[1:]:
        return stop(a[1:])
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main())
