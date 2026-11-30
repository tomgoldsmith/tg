# tg

A durable task graph on the command line, with a [copybook](#copybook) beside it for staging changes to user-facing wording. An engineering-manager agent keeps its plan in it, engineer agents update their tasks from their own worktrees, and `tg ready` answers "what can start now". Every command but the interactive `tg view` takes `--json` and prints a stable JSON value; without it, the output is a compact table for people.

## Install

```sh
cargo install --path .
which tg
```

## Where graphs live

One JSON file per graph at `$TG_HOME/<graph>.json`. `TG_HOME` defaults to `~/.claude/taskgraph/`, created on the first write. It must be an absolute path; a leading `~/` is expanded from `HOME`. Pick the graph with `--graph <name>` or `TG_GRAPH`. Graph names and task IDs match `[A-Za-z0-9][A-Za-z0-9_-]*`; a graph with a prefix numbers its task IDs for you, as in [Task IDs](#task-ids).

Every change takes an exclusive lock on `<graph>.lock`, writes `.<graph>.json.tmp` in the same directory, fsyncs it and renames it over the graph, so concurrent `tg` calls from several agents all land and a reader never sees a half-written file. Once the rename lands the change is saved: if the directory cannot be fsynced afterwards, `tg` prints a warning on stderr and still exits 0. Reads take a shared lock. The file starts with `"version": 1`, or `"version": 2` for a graph with a prefix, keeps tasks sorted by ID and is byte-stable when saved unchanged, so it diffs cleanly. A graph's `prefix` and `last_number` are left out of the file until it has a prefix, so graphs made before prefixes existed keep version 1 and their bytes.

`tg` refuses a file it cannot fully understand rather than lose data when it saves: a newer format version, a field it does not know, or a `"name"` that does not match the file name (a graph file copied to a new name, say).

## A manager agent's session

```sh
export TG_GRAPH=billing
tg init billing --prefix bill
tg objective "Customers can pay invoices by card"
tg criterion add "Card payment works end to end on staging"   # C1
tg criterion add "Refunds reconcile in the finance export"    # C2
tg add "Schema migration" --repo api                         # bill-01
tg add "API endpoint" --repo api --dep bill-01               # bill-02
tg add "CMS screen" --repo web --dep bill-01                 # bill-03
tg add "End-to-end check" --dep bill-02 --dep bill-03        # bill-04
tg ready                                   # bill-01
tg set bill-01 --state in_progress --owner eng-1 --branch feat/a --worktree ../api-a
tg note bill-01 "migration needs a backfill" --by eng-1
tg decide "Backfill in a separate job" --by em --default --task bill-01
tg set bill-01 --state review --head 1a2b3c4 --pr 101
tg add "Fix bill-01 review findings" --dep bill-01           # bill-05
tg set bill-01 --state done
tg ready                                   # bill-02, bill-03 and bill-05
tg blocked                                 # bill-04, waiting on bill-02 and bill-03
tg rule D1 --by tom
tg criterion met C1 --by tom --evidence "staging run, 30 Nov"
tg status                                  # not done: 1 of 2 criteria open
tg graph > billing.mmd
```

## Objective

A graph can say what its work is for, and how you will know it is done. `tg objective <text>` sets the objective, and each criterion added with `tg criterion add` is one thing that has to be true: C1, C2, …, in the order they are added.

Each criterion is `open`, `met` or `dropped`. A person signs one off with `tg criterion met <C> --by WHO`, and `--evidence` records what shows it, such as a PR, a test run or a check on staging. `tg criterion drop <C> --by WHO --reason WHY` takes one out of the count without losing it, so its ID is never handed out again. `tg criterion reopen` takes a met or dropped criterion back to open.

The graph is done when at least one criterion still counts and every one that does is met. Tasks do not decide it: finishing every task does not meet a criterion, and a graph can be done with tasks left over. `tg status` shows the objective, the criteria and whether the graph is done, and counts the unfinished tasks beside it. The viewer's header shows how many criteria are met, and its Objective tab shows each one.

A graph with an objective or a criterion is saved as format version 3, which a `tg` from before objectives cannot read: it asks to be upgraded. A graph without either keeps version 1 or 2 and its bytes.

## Briefs

A task's brief is what an agent needs to do it without asking: the goal, the context, the files to start from, how to know it is finished and what is out of scope. `tg add` and `tg set` take it as `--brief TEXT`, or from a file with `--brief-file PATH`, where `-` reads stdin, so a long brief can come from a heredoc. `tg show` prints it in full and the viewer shows it in the task's detail. A graph with a brief is saved as format version 3, as one with an [objective](#objective) is.

## Task IDs

A graph made with `tg init <name> --prefix <p>`, or given one later with `tg prefix <p>`, numbers its tasks `<p>-01`, `<p>-02`, … (Tom, 27 Nov 2026). The prefix is up to 8 lowercase letters and digits, starting with a letter: `roll`, `memo`, `tg`. Pick one per graph, short and named for the work.

- `tg add <title>`, with one argument, takes the next number: the highest number the graph has taken, plus one. Numbers have two digits and grow to three past 99 (`roll-99`, `roll-100`).
- `tg add <ID> <title>`, with two, takes the ID given. On a graph with a prefix it must be the next ID, spelled as `tg` spells it (`roll-07`, not `roll-7` or `ROLL-07`); anything else, a number skipped ahead included, is refused with the next ID to use instead.
- One argument is always the title, even one that looks like an ID: `tg add roll-05` adds the next task titled `roll-05`, and says so on stderr. Take each new ID from the output (`added roll-05`, or `id` under `--json`) before naming it in a `--dep`.
- Numbers only go up. A removed task's number is never handed out again: the graph keeps the highest number taken in `last_number`.
- A fix round is a new task with the next number and a dependency on the task it fixes, not a suffix on the reviewed task's ID:

  ```sh
  tg add "Fix roll-03 review findings" --dep roll-03          # roll-07
  ```

- A graph with a prefix is saved as format version 2, which a `tg` from before prefixes cannot read: it asks to be upgraded.
- A prefix cannot change once set: briefs, branches and notes already name the IDs. `tg prefix` with the same prefix again changes nothing. Setting a prefix on a graph that has tasks keeps their IDs and counts on from the highest `<p>-NN` among them, so `roll-04` already in the graph makes the next `roll-05`.

A graph with no prefix works as it always has: every `tg add` names its ID, in any form the ID pattern allows, and `tg add <title>` alone is refused.

## Commands

| Command | Does |
|---|---|
| `tg init <name> [--prefix P]` | Create a graph; fails if it exists. `--prefix` numbers its tasks `P-01`, `P-02`, …; see [Task IDs](#task-ids) |
| `tg prefix <P>` | Number a graph's tasks `P-NN` from now on. Refuses to change a prefix once set; the same prefix again changes nothing |
| `tg graphs` | List graphs in `$TG_HOME`, with `P-NN` beside each graph that has a prefix |
| `tg add [ID] <title> [--brief TEXT \| --brief-file PATH] [--repo R] [--branch B] [--worktree P] [--owner O] [--dep ID]...` | Add a task in `todo`; fails if the ID exists, a dep is unknown or the task names itself as a dep. One argument is the title, and the task takes the graph's next `P-NN` ID; two are the ID and the title. A graph with a prefix takes only its next `P-NN` ID, and one without needs the ID; see [Task IDs](#task-ids). `--worktree` is stored as an absolute path, joined to the current directory with symlinks left as given, whether or not it exists yet |
| `tg set <ID> [--state S] [--title T] [--brief TEXT \| --brief-file PATH] [--repo R] [--branch B] [--worktree P] [--head SHA] [--pr N] [--owner O] [--clear FIELD]...` | Change only the given fields; `--worktree` is made absolute as for `add`. `--clear` takes `brief`, `repo`, `branch`, `worktree`, `head`, `pr` or `owner` |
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
| `tg objective <text>` | Set what the graph's work is for, replacing any objective it has; see [Objective](#objective) |
| `tg criterion add <text> [--by WHO]` | Add a criterion C1, C2…, open |
| `tg criterion met <C> --by WHO [--evidence TEXT]` | Sign an open criterion off as met |
| `tg criterion drop <C> --by WHO --reason TEXT` | Stop a criterion counting towards done; it keeps its ID |
| `tg criterion reopen <C>` | Take a met or dropped criterion back to open |
| `tg status` | The objective, its criteria, whether the graph is done, and how many tasks are unfinished |
| `tg skill install [--dir DIR] [--force]` | Install the tg-orchestrate Claude Code skill that ships with this tg; see [Orchestration skill](#orchestration-skill). Refuses to replace an installed copy without `--force` |
| `tg view` | Browse the graph, a copybook or both in a read-only terminal viewer that reloads as the files change; see [Viewer](#viewer). Refuses `--json` |

States: `todo`, `in_progress`, `review`, `blocked`, `done`, `dropped`. A `done` or `dropped` dep no longer holds anything up.

Line breaks in titles and notes print as spaces in the tables; `tg graph` keeps them as `<br>` in Mermaid labels and `\n` in dot labels. If stdout closes early, as in `tg list | head -1`, `tg` stops quietly and exits 0.

## JSON output

With `--json`, stdout carries one JSON value. Every optional field is present, as `null` when unset. Timestamps are RFC 3339 UTC to the second. Keys print in alphabetical order.

A task, printed by `add` (with the ID it took), `set`, `note`, `dep add`, `dep rm`, and in arrays by `list` and `ready`:

```json
{
  "branch": "feat/a",
  "brief": "Goal: …\nAcceptance: …",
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
| `init` | The new graph: `{ "created_at", "criteria": [], "decisions": [], "last_number", "name", "objective": null, "prefix", "tasks": [], "version" }`, where `version` is 1, or 2 with a prefix. `prefix` is `null` for a graph without one, and `last_number`, the highest number taken, is `0` with one and `null` without |
| `prefix` | `{ "name": "billing", "next_id": "bill-05", "prefix": "bill" }` |
| `graphs` | `["billing", "other"]`, names only |
| `decide`, `rule` | A decision; `decisions` prints an array of them |
| `criterion add`, `met`, `drop`, `reopen` | A criterion |
| `status`, `objective` | `{ "criteria": [<criterion>], "done": false, "name": "billing", "objective": "…", "open": ["C2"], "tasks": { "todo": 1, "in_progress": 0, "review": 0, "blocked": 0, "done": 3, "dropped": 0, "unfinished": 1 } }`, where `open` lists the open criteria and `objective` is `null` when unset |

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

A criterion:

```json
{
  "at": "2026-11-30T09:00:00Z",
  "by": "em",
  "closed_at": "2026-11-30T10:00:00Z",
  "closed_by": "tom",
  "id": "C1",
  "note": "staging run, 30 Nov",
  "status": "met",
  "text": "Card payment works end to end on staging"
}
```

`status` is `open`, `met` or `dropped`. `closed_at` and `closed_by` say when and by whom it was met or dropped, and `note` holds the evidence or the reason; all three are `null` while it is open.

Errors go to stderr with exit status 1 (2 for a usage error). With `--json`, stderr carries only `{"error": "..."}`.

## Viewer

`tg view` opens a read-only terminal viewer on the graph from `--graph` or `TG_GRAPH`, the [copybook](#copybook) from `--book` or `TG_BOOK`, or both. With no graph and no `--book`, you pick a graph from the ones in `$TG_HOME` first, and a book from `TG_BOOK` is shown beside it. `--book` naming no book is an error; `TG_BOOK` naming no book is not, since it is often set for the copy commands: the viewer opens without a Copy tab and says `TG_BOOK names no book <name>` in the status line. A graph gets the Tasks, Chart, Decisions and Objective tabs and a book gets a Copy tab; with only a book, Copy is the only tab. It never writes the graph or the book. It re-reads each file whenever it changes, keeps the selection on the same task or entry and shows the time of the last reload in the header, beside the graph's name and its `P-NN` numbering when it has a prefix. If a read fails, it keeps showing the last good read and puts the error in the status line.

```sh
tg view --graph billing
tg view --graph billing --book web
```

The Tasks tab lists tasks with every dep before the tasks that wait for it; `●` marks the tasks `tg ready` would list. The detail pane shows every field, deps and dependents with their states, and notes newest first. The Decisions tab lists decisions with live defaults highlighted, and who ruled and when. The Objective tab shows the objective and whether the graph is done above the criteria; the detail pane shows who added the selected criterion, who signed it off or dropped it and when, and the evidence or reason. Its label counts the met criteria, `Objective (1/2)`, and shows `Objective ✓` once the graph is done. Below 100 columns the list sits above the detail.

The Copy tab lists entries in ID order with their status (draft dim, proposed yellow, approved green, kept blue, applied grey), audience, kind and current text; the header counts entries per status and how many are pending apply (approved). The detail pane shows the file, kind, audience and task, who approved or kept it, the applied sha, the last check, the current text in full, and below it the approved proposal, or the latest one while none is approved, with the words that differ highlighted. Then every proposal newest first, and the notes. `c` looks for the selected entry's text in its file, as `tg copy check` does: the same matching, and the same [files root](#where-books-live), `TG_COPY_ROOT`, else the same place in the worktree `tg view` was started in when it belongs to the book's repo, else the book's root. The viewer has no `--root`. The check line names the root it read, as in `found (line 3) in ~/src/web-copy`, and stays until a reload changes that entry; the viewer never runs a check on its own, because it reads project files. Below 100 columns the list sits above the detail.

The Chart tab stacks tasks top to bottom in dependency layers: a task sits one row below the deepest task it depends on, and lines run from each dep down to the tasks waiting for it. A row wider than the screen wraps onto extra lines. A dep that is not in the line of boxes directly above is named in the box as `↑ A, B` instead of drawn. The selected task's whole upstream and downstream chain stays bright and the rest is dimmed.

| Key | Does |
|---|---|
| `j` / `k`, `↓` / `↑`, `Home` / `End` | Move; in the chart, to the nearest box a row down or up |
| `h` / `l`, `←` / `→` | Chart: move along a row |
| `Tab` | Next tab: Tasks, Chart, Decisions, Copy |
| `f` | Step the state filter: all, in_progress, review, blocked, todo, done, dropped. Copy: step the status filter: all, draft, proposed, approved, kept, applied |
| `a` | Copy: step the audience filter: all, customer, staff |
| `p` | Copy: show only approved entries, pending apply |
| `r` | Show only ready tasks |
| `/` | Filter on ID and title; Copy: on ID, current text and proposals. `Enter` keeps it, `Esc` clears it |
| `Esc` | Clear every filter: text, state and ready only; Copy: text, status, audience and pending only |
| `c` | Copy: look for the selected entry's text in its file, under the root `tg copy check` would use |
| `s` | Sort by dependencies, or by state: in_progress, review, blocked, todo, done, dropped |
| `Enter` | Chart: show the selected task in the Tasks tab |
| `d` | Chart: hide done and dropped tasks; their dependents move up |
| `?` | Help |
| `q` | Quit |

## Copybook

A copybook stages changes to a project's user-facing copy. Each wording change otherwise pays the whole loop on its own: find the string, edit it, update the test that asserts it, run the checks, get it reviewed. In a copybook, agents capture each string, propose and approve new wording without touching code or running a build, and then one engineer applies every approved change in a single pass. The code stays the source of truth: nothing loads a copybook at run time, and `tg copy check` tells you when the book and the code disagree. `tg view --book <name>` browses a book read-only; see the Copy tab in [Viewer](#viewer).

The workflow:

1. **Capture.** `tg copy add` records a string as it is in the code now, with the file that holds it, what kind of copy it is and who reads it. It starts as `draft`.
2. **Iterate.** `tg copy propose` adds numbered proposals (`proposed`); `tg copy approve` picks one (`approved`) and `tg copy keep` decides the current wording stays (`kept`). `tg copy reopen` takes either decision back. None of this touches the code.
3. **Apply in one pass.** `tg copy pending` is the worklist: every approved entry with its file, its current text, the new text and where each of them is in the file. The engineer edits the code and the tests that assert the strings, commits once, and runs `tg copy applied <ID> --sha <commit>` for each entry. Run from the engineer's worktree, `pending` shows each edited entry's current text `missing` and its new text `found` before anyone runs `applied`. `applied` checks the file first, then makes the new text the entry's current text (`applied`).

### Where books live

One file per project at `$TG_HOME/<book>.copy.json`, beside the graphs and under the same rules: the same name pattern, an exclusive lock on `<book>.copy.lock` for every change, an atomic write, and a refusal to load a newer format version, an unknown field or a `"name"` that does not match the file name. Pick the book with `--book <name>` or `TG_BOOK`; `--book` goes after `copy`, as in `tg copy --book web list`. A book and a graph with the same name are separate files: `tg graphs` lists only graphs and `tg copy books` only books.

A book records the canonical path of the project repo as its `root`, with `..` and symlinks resolved, set by `tg copy init --root <path>` (the current directory by default). Every entry's `file` is relative to it. `add` and `set` refuse an absolute path or one that leads outside the root, and store the path with `.` and `..` resolved. When `check`, `pending` and `applied` read a file that a symlink takes outside the root they read from, they refuse it and say so in the check's `error`.

`check`, `pending` and `applied` read each entry's file from a root they work out each time, and print it: as a `root` line in the human output and a `"root"` field in the JSON. The viewer's `c` key works it out the same way from the directory `tg view` was started in, without `--root`, and names it in the check line.

1. `--root <path>`, or `TG_COPY_ROOT`, when given.
2. Otherwise, when the current directory is inside a git worktree of the same repo as the book's root (`git rev-parse --git-common-dir` resolves to the same directory), the top level of that worktree, plus the book root's path below its own top level. An engineer applying copy in their own worktree checks their own files, while `pending` run from the main checkout still sees the code there. When that worktree has no such directory, they read the book's root and say so: `root ~/src/web (this worktree has no web)` in the human output and `"root_note": "this worktree has no web"` in the JSON.
3. Otherwise the book's root.

### Placeholders

Write the parts of a string the code fills in as `{name}` tokens: `This email would carry {size} of attachments`. `{{` and `}}` are literal braces, and a brace that opens or closes no token is kept as written.

- `propose` refuses wording whose placeholders differ from the current text's, counting repeats, and names the missing and extra tokens: `missing {size}; extra {limit}`. `--force` proposes it anyway.
- `approve` checks the chosen proposal against the current text the same way, since `set --text` may have changed the text after the proposal was made; `--force` approves it anyway.
- `set --text` on an approved entry checks the approved proposal against the new text the same way and keeps the approval; `--force` keeps it even when they differ.
- When `check`, `pending` and `applied` look for a text in the code, each `{name}` matches a run of one or more characters on the same line, so `{size}` matches `${formatBytes(size)}`.
- Any run of whitespace in the text matches any run of whitespace in the file, line breaks and indentation included, so wording a formatter such as Prettier wrapped across lines is still found. Whitespace at the start and end of the text is ignored, so a string captured with its indentation still matches inside `<p>…</p>`. A match is reported on the line where its wording starts, after any leading placeholders. Files with CRLF line endings are read as LF. Everything else must match exactly: straight and curly quotes are different copy.

### Commands

| Command | Does |
|---|---|
| `tg copy init <book> [--root P]` | Create a book for the repo at `P`; fails if it exists or `P` is not a directory |
| `tg copy books` | List books in `$TG_HOME` |
| `tg copy add <ID> <text> --file F --kind K --audience A [--task T] [--note N]` | Capture a string as `draft`. IDs follow the task ID pattern |
| `tg copy set <ID> [--text T] [--file F] [--kind K] [--audience A] [--task T] [--clear task] [--force]` | Change only the given fields, for when the code changed underneath the entry |
| `tg copy propose <ID> <text> --by WHO [--note N] [--force]` | Add proposal 1, 2, … and set `proposed`, dropping any approval or keep. Refused on an applied entry: add a new entry instead |
| `tg copy approve <ID> --by WHO [--proposal N] [--force]` | Approve proposal `N`, the latest by default, and set `approved`. Refused without proposals, on an applied entry, and when the proposal's placeholders differ from the current text's |
| `tg copy keep <ID> --by WHO` | Keep the current text and set `kept`. Refused on an applied entry |
| `tg copy reopen <ID>` | Take an approved or kept entry back to `proposed`, or to `draft` if it has no proposals |
| `tg copy note <ID> <text> [--by WHO]` | Append a note |
| `tg copy list [--status S]... [--audience A] [--kind K] [--task T] [--file F]` | Table of ID, status, audience, kind, current text and, for an approved or proposed entry, the approved or latest proposed text, each cut to 40 characters |
| `tg copy show <ID>` | Everything about one entry, with every proposal; `*` marks the approved one |
| `tg copy check [<ID>...] [--root P]` | Look for the current text in `root/file` for every entry not yet applied, or the IDs given. Reports `found` (exactly once), `missing` or `multiple(n)`, with line numbers. When it is missing and the root is in a git repo, it searches the repo with `git grep -F` on the longest run of wording without a placeholder or whitespace, tracked files and untracked ones that are not ignored (with `grep.fullName`, `grep.fallbackToNoIndex` and colour pinned, so your git config does not change the result), confirms each hit with the full match and lists the candidates as `file:line`, so `set --file` can fix the entry. Exits 0 whatever it finds |
| `tg copy pending [--root P]` | Approved entries with their new text: the worklist for applying them. Each gets the same check for its current text, and a `new:` line with the same check for the new text |
| `tg copy applied <ID> --sha SHA [--force] [--root P]` | Record an approved entry as applied. Refuses, and names the root it read and what it found, unless the new text is in `root/file` exactly once and the old text is gone from it, apart from matches whose wording, from the first word after any leading placeholders, lies inside a match of the new text (so `Save` → `Save changes` and `{n} files` → `Removed {n} files` pass, while `Save your changes` → `Save` does not until the old wording is gone); `--force` records it anyway. Then makes the new text the current `text`, sets `applied` and records the sha and time |
| `tg copy rm <ID>` | Remove an entry |

Kinds: `button`, `label`, `heading`, `body`, `error`, `toast`, `empty`, `notification`, `email`, `tooltip`, `other`. Audiences: `customer`, `staff`. Statuses: `draft`, `proposed`, `approved`, `kept`, `applied`.

### Copybook JSON

Output follows the rules in [JSON output](#json-output). An entry, printed by `add`, `set`, `propose`, `approve`, `keep`, `reopen`, `note`, `applied` and `show`, and in an array by `list`:

```json
{
  "applied_at": "2026-11-26T16:20:00Z",
  "applied_sha": "1a2b3c4",
  "approved": 1,
  "approved_by": "tom",
  "audience": "staff",
  "created_at": "2026-11-26T15:55:53Z",
  "file": "src/upload.tsx",
  "id": "SIZE",
  "kept_by": null,
  "kind": "error",
  "notes": [{ "at": "2026-11-26T15:55:53Z", "by": null, "text": "shown when the total is over the limit" }],
  "proposals": [
    {
      "at": "2026-11-26T16:01:00Z",
      "by": "writer",
      "n": 1,
      "note": "name the limit",
      "text": "This email has {size} of attachments, over the 7 MB limit"
    }
  ],
  "status": "applied",
  "task": "CP-1",
  "text": "This email has {size} of attachments, over the 7 MB limit",
  "updated_at": "2026-11-26T16:20:00Z"
}
```

`approved` is the number of the approved proposal. `approve` sets it with `approved_by`, and `applied` keeps both as a record of what was applied. `keep` sets `kept_by`. Each change of status clears whichever of them no longer holds.

A check result:

```json
{
  "candidates": [{ "file": "src/stage.ts", "line": 1 }],
  "count": 0,
  "error": "cannot read src/old.tsx: No such file or directory (os error 2)",
  "lines": [],
  "result": "missing"
}
```

`result` is `found`, `missing` or `multiple`, and `count` and `lines` say how many matches there are and where they start. `candidates` is `[]` unless the text is missing, and `null` when the repo search could not run, such as outside a git repo; `error` then says why. `error` also names a file that could not be read.

Other commands:

| Command | JSON |
|---|---|
| `init` | The new book: `{ "created_at", "entries": [], "name", "root", "version": 1 }` |
| `books` | `["web"]` |
| `check` | An array of `{ "check", "file", "id", "root", "root_note", "text" }`, where `root` is the directory the file was read from and `root_note` is `null`, or says why it is not the worktree you ran it in |
| `pending` | An array of `{ "audience", "check", "file", "id", "kind", "new_check", "new_text", "root", "root_note", "task", "text" }`, where `check` is the result for the current `text` and `new_check` the result for `new_text`, both shaped like a check result |
| `applied` | The entry, with `"root"` and `"root_note"` added, as for `check` |
| `rm` | `{ "removed": <entry> }` |

### A manager agent's session

```sh
export TG_BOOK=web
tg copy init web --root ~/src/web

# Capture: one entry per string the change touches
tg copy add SAVE "Save" --file src/upload.tsx --kind button --audience customer --task CP-1
tg copy add SIZE "This email would carry {size} of attachments" \
  --file src/upload.tsx --kind error --audience staff
tg copy add CANCEL "Cancel" --file src/upload.tsx --kind button --audience customer
tg copy check                       # every entry found once before anyone proposes

# Iterate: no code, no builds
tg copy propose SIZE "Attachments come to {limit}" --by writer
                                    # refused: missing {size}; extra {limit}
tg copy propose SIZE "This email has {size} of attachments, over the 7 MB limit" --by writer
tg copy propose SAVE "Save changes" --by writer
tg copy approve SIZE --by tom
tg copy approve SAVE --by tom
tg copy keep CANCEL --by tom

# Apply in one pass: hand the worklist to one engineer
tg copy --json pending > copy-worklist.json
#   ... the engineer edits src/upload.tsx and the tests that assert the strings in their
#   worktree, commits 1a2b3c4, and runs `applied` from that worktree ...
tg copy applied SAVE --sha 1a2b3c4
tg copy applied SIZE --sha 1a2b3c4
tg copy pending                     # no approved entries
tg copy check SAVE SIZE             # the new wording, found once each
```

## Orchestration skill

`skills/tg-orchestrate` is a Claude Code skill that runs a piece of work through a graph. It agrees an objective and its criteria with you, plans tasks with briefs, and hands ready tasks to subagents in their own worktrees. Each task is committed, then reviewed, and review findings become a fix task of their own. Tasks are grouped into PR slices, and a task merges into its slice's branch once its review is clean. When a slice is complete, the orchestrator opens its PR, stacked on the slice it depends on, and babysits it until it is merged, running the `pr-pass.js` workflow to fix failing checks, answer review comments and resolve conflicts. It checks in every 3 minutes, never merges a PR, and asks you to sign the criteria off until `tg status` says done. It ships inside tg, so the skill always matches the tg you have. Install it, then start it in Claude Code with `/tg-orchestrate`, or `/tg-orchestrate <graph>` to resume a graph:

```sh
tg skill install              # writes ~/.claude/skills/tg-orchestrate ($CLAUDE_CONFIG_DIR/skills when set)
tg skill install --force      # after upgrading tg, to replace the installed copy
```

To work on the skill itself, link the repo's copy instead, so your edits take effect at once: `ln -s "$PWD/skills/tg-orchestrate" ~/.claude/skills/tg-orchestrate`.
