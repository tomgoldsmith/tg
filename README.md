# tg

A durable task graph on the command line. An engineering-manager agent keeps its plan in it, engineer agents update their tasks from their own worktrees, and `tg ready` answers "what can start now". Every command but the interactive `tg view` takes `--json` and prints a stable JSON value; without it, the output is a compact table for people.

## Install

```sh
cargo install --path .
which tg
```

## Where graphs live

One JSON file per graph at `$TG_HOME/<graph>.json`. `TG_HOME` defaults to `~/.claude/taskgraph/`, created on the first write. It must be an absolute path; a leading `~/` is expanded from `HOME`. Pick the graph with `--graph <name>` or `TG_GRAPH`. Graph names and task IDs match `[A-Za-z0-9][A-Za-z0-9_-]*`.

Every change takes an exclusive lock on `<graph>.lock`, writes `.<graph>.json.tmp` in the same directory, fsyncs it and renames it over the graph, so concurrent `tg` calls from several agents all land and a reader never sees a half-written file. Once the rename lands the change is saved: if the directory cannot be fsynced afterwards, `tg` prints a warning on stderr and still exits 0. Reads take a shared lock. The file starts with `"version": 1`, keeps tasks sorted by ID and is byte-stable when saved unchanged, so it diffs cleanly.

`tg` refuses a file it cannot fully understand rather than lose data when it saves: a newer format version, a field it does not know, or a `"name"` that does not match the file name (a graph file copied to a new name, say).

## A manager agent's session

```sh
export TG_GRAPH=billing
tg init billing
tg add A "Schema migration" --repo api
tg add B "API endpoint" --repo api --dep A
tg add C "CMS screen" --repo web --dep A
tg add D "End-to-end check" --dep B --dep C
tg ready                                   # A
tg set A --state in_progress --owner eng-1 --branch feat/a --worktree ../api-a
tg note A "migration needs a backfill" --by eng-1
tg decide "Backfill in a separate job" --by em --default --task A
tg set A --state done --head 1a2b3c4 --pr 101
tg ready                                   # B and C
tg blocked                                 # D, waiting on B and C
tg rule D1 --by tom
tg graph > billing.mmd
```

## Commands

| Command | Does |
|---|---|
| `tg init <name>` | Create a graph; fails if it exists |
| `tg graphs` | List graphs in `$TG_HOME` |
| `tg add <ID> <title> [--repo R] [--branch B] [--worktree P] [--owner O] [--dep ID]...` | Add a task in `todo`; fails if the ID exists, a dep is unknown or the task names itself as a dep. `--worktree` is stored as an absolute path, joined to the current directory with symlinks left as given, whether or not it exists yet |
| `tg set <ID> [--state S] [--title T] [--repo R] [--branch B] [--worktree P] [--head SHA] [--pr N] [--owner O] [--clear FIELD]...` | Change only the given fields; `--worktree` is made absolute as for `add`. `--clear` takes `repo`, `branch`, `worktree`, `head`, `pr` or `owner` |
| `tg dep add <ID> <DEP>` | Make ID wait for DEP. Refuses a cycle and names it: `A -> C -> B -> A`. Adding an existing edge changes nothing |
| `tg dep rm <ID> <DEP>` | Remove the edge; fails if it is not there |
| `tg rm <ID> [--force]` | Remove a task. Refuses while others depend on it; `--force` also removes those edges |
| `tg note <ID> <text> [--by WHO]` | Append a note |
| `tg show <ID>` | One task, with its dependents |
| `tg list [--state S]... [--repo R]` | Table of tasks |
| `tg ready` | Tasks in `todo` whose deps are all `done` or `dropped` |
| `tg blocked` | Unfinished tasks that are in `blocked` or wait on at least one unfinished dep, with those deps. A dep that is not in the graph shows as `X (missing)`; a task in `blocked` with no dep holding it shows `state: blocked` |
| `tg graph [--format mermaid\|dot]` | The graph; an edge points from a dep to the task waiting for it |
| `tg decide <text> --by WHO [--default] [--task ID]...` | Record decision D1, D2…; `--default` makes it a live default |
| `tg decisions` | List decisions |
| `tg rule <DID> --by WHO` | Turn a live default into a ruling |
| `tg view` | Browse the graph in a read-only terminal viewer that reloads as the file changes; see [Viewer](#viewer). Refuses `--json` |

States: `todo`, `in_progress`, `review`, `blocked`, `done`, `dropped`. A `done` or `dropped` dep no longer holds anything up.

Line breaks in titles and notes print as spaces in the tables; `tg graph` keeps them as `<br>` in Mermaid labels and `\n` in dot labels. If stdout closes early, as in `tg list | head -1`, `tg` stops quietly and exits 0.

## JSON output

With `--json`, stdout carries one JSON value. Every optional field is present, as `null` when unset. Timestamps are RFC 3339 UTC to the second. Keys print in alphabetical order.

A task, printed by `add`, `set`, `note`, `dep add`, `dep rm`, and in arrays by `list` and `ready`:

```json
{
  "branch": "feat/a",
  "created_at": "2026-11-26T15:06:04Z",
  "deps": ["A"],
  "head": "1a2b3c4",
  "id": "B",
  "notes": [{ "at": "2026-11-26T15:07:00Z", "by": "eng-1", "text": "needs a backfill" }],
  "owner": "eng-1",
  "pr": 101,
  "repo": "api",
  "state": "review",
  "title": "API endpoint",
  "updated_at": "2026-11-26T15:07:00Z",
  "worktree": "/Users/em/src/api-b"
}
```

Other commands:

| Command | JSON |
|---|---|
| `show` | A task plus `"dependents": ["D"]` |
| `blocked` | An array of tasks, each plus `"waiting_on": ["B", "C"]`, every dep holding it, and `"missing": ["C"]`, those of them not in the graph. `waiting_on` is `[]` for a task in `blocked` that no dep holds |
| `rm` | `{ "removed": <task>, "unlinked": ["IDs that lost an edge"] }` |
| `graph` | `{ "format": "mermaid", "text": "flowchart TD\n..." }` |
| `init` | The new graph: `{ "created_at", "decisions": [], "name", "tasks": [], "version": 1 }` |
| `graphs` | `["billing", "other"]` |
| `decide`, `rule` | A decision; `decisions` prints an array of them |

A decision:

```json
{
  "at": "2026-11-26T15:08:00Z",
  "by": "em",
  "id": "D1",
  "ruled_at": "2026-11-26T16:00:00Z",
  "ruled_by": "tom",
  "status": "ruled",
  "tasks": ["A"],
  "text": "Backfill in a separate job"
}
```

`status` is `ruled` or `live-default`. `ruled_by` and `ruled_at` are `null` until `tg rule` turns a live default into a ruling; a decision recorded without `--default` is ruled from the start and keeps them `null`.

Errors go to stderr with exit status 1 (2 for a usage error). With `--json`, stderr carries only `{"error": "..."}`.

## Viewer

`tg view` opens a read-only terminal viewer on the graph from `--graph` or `TG_GRAPH`, or on one you pick from the graphs in `$TG_HOME`. It never writes the graph. It re-reads the file whenever it changes, keeps the selection on the same task and shows the time of the last reload in the header. If a read fails, it keeps showing the last good read and puts the error in the status line.

```sh
tg view --graph billing
```

The Tasks tab lists tasks with every dep before the tasks that wait for it; `●` marks the tasks `tg ready` would list. The detail pane shows every field, deps and dependents with their states, and notes newest first. The Decisions tab lists decisions with live defaults highlighted, and who ruled and when. Below 100 columns the list sits above the detail.

The Chart tab stacks tasks top to bottom in dependency layers: a task sits one row below the deepest task it depends on, and lines run from each dep down to the tasks waiting for it. A row wider than the screen wraps onto extra lines. A dep that is not in the line of boxes directly above is named in the box as `↑ A, B` instead of drawn. The selected task's whole upstream and downstream chain stays bright and the rest is dimmed.

| Key | Does |
|---|---|
| `j` / `k`, `↓` / `↑`, `Home` / `End` | Move; in the chart, to the nearest box a row down or up |
| `h` / `l`, `←` / `→` | Chart: move along a row |
| `Tab` | Next tab: Tasks, Chart, Decisions |
| `f` | Step the state filter: all, in_progress, review, blocked, todo, done, dropped |
| `r` | Show only ready tasks |
| `/` | Filter on ID and title; `Enter` keeps it, `Esc` clears it |
| `Esc` | Clear every filter: text, state and ready only |
| `s` | Sort by dependencies, or by state: in_progress, review, blocked, todo, done, dropped |
| `Enter` | Chart: show the selected task in the Tasks tab |
| `d` | Chart: hide done and dropped tasks; their dependents move up |
| `?` | Help |
| `q` | Quit |
