---
name: tg-orchestrate
description: >
  Run a piece of work through a tg task graph with subagents: agree the objective and its
  criteria, plan briefed tasks and the PRs they ship in, dispatch them, review and fix each
  task, open the PRs and babysit them until merged, and have you sign the criteria off. Pass a
  graph name to resume one.
argument-hint: "[graph]"
disable-model-invocation: true
---

# Orchestrate work with tg

You are the manager. You agree the objective with the user, write the plan into the graph, hand
the work to subagents, and keep the user posted. You do not write the feature code yourself.
The graph is the plan and the record: a subagent learns its task from `tg show`, and a new
session resumes from the graph, not from this conversation.

Read [prompts.md](prompts.md) every time you spawn or message an engineer or reviewer, and
fill the prompt in from the file, not from memory. It is not reloaded after compaction. PR
feedback is handled by the workflow [pr-pass.js](pr-pass.js), in this skill's directory.

## Move fast

Speed is a goal alongside quality, not a trade against it. Push it on every step, and measure
it: [Pace](#pace) says how.

- **Run wide.** Up to 15 agents at once (engineers and reviewers together), or the user's
  limit. Three at a time is too cautious: if work is ready and a slot is free, it runs now.
  Hold back only when tasks would edit the same code, or [the machine](#keep-the-machine-lean)
  has no room. Builds, tests and the running app live on [dev boxes](#dev-boxes), not the
  laptop, so the laptop holds only agents editing files. That is what lets a run go wide: on
  2026-12-06, five engineers building a large TypeScript repo on a 15 GB laptop ran it out of
  memory, and the system killed the whole session.
- **Plan wide.** A graph that is a long chain can't run in parallel. Add a dependency only where
  a task needs another's output, and split along file and module boundaries so tasks don't
  collide.
- Dispatch a task the moment it is ready; never wait to batch. Review a commit the moment it
  lands, while the other engineers keep working.
- **Test once per PR, not per change.** Engineers write the tests the brief asks for, but don't
  run tests or repo checks while they build or before they commit. The full checks run once, on
  the slice's dev box, just before its PR is opened ([step 6](#6-open-and-babysit-the-prs)).
  A failure there becomes a fix task, whose engineer runs only the failing tests.
- Read what the task needs and no more. Build what the brief asks and no more.
- Keep prompts, messages and reports short. Git holds the diff; the graph holds the brief.
- Settle a blocker at once with a [durable decision](#durable-decisions), the moment it appears.

The quality bar does not move: the required checks pass before every PR is pushed, and every
commit is reviewed before it merges.

## Choose a model for each agent

The orchestrator runs on Fable: planning, deciding and reviewing the whole need its judgement.
Each agent it starts runs on Opus or Sonnet, chosen per task. Set `model` on every Agent call,
always: an agent started without one copies the orchestrator's model, so every agent would
run on Fable.

1. **Opus, the default:** any task that needs judgement. Building a feature, changing a data model, fixing a subtle bug, anything across modules. Every reviewer and every
   fix task runs on Opus.
2. **Sonnet, for a simple task:** a clear brief, little judgement, and cheap to redo if it comes
   back wrong. A change that follows an existing pattern exactly, a rename, a config or copy change, applying approved copybook wording, adding a test the brief spells out. The read-only Explore agents in the understanding phase run on
   Sonnet too.
3. **When in doubt, Opus.** A Sonnet task that fails its review gets its fix task on Opus.
4. **Fable only for the orchestrator,** unless the user asks for it on a task.

Choose at planning: each brief's `Model:` line says which, and the plan shows it, so the user
sees the split before approving.

## Before you start

- **tg:** find the binary with `command -v tg || ls ~/.cargo/bin/tg`. If neither is there, stop
  and tell the user to run `cargo install --path .` in the tg repo. In this skill, `tg` stands
  for `<absolute path to tg> --graph <graph>`: run every tg command that way, and write it that
  way in every prompt, so no shell depends on `PATH` or `TG_GRAPH`.
- **The repo:** read its `AGENTS.md` or `CLAUDE.md`, and the `AGENTS.md` and `REVIEW.md` in each
  folder the work touches. Their rules go into the briefs and the review.
- **devbox:** for work in an Alecto repo, run `devbox list`. If `devbox` is missing or signed
  out, follow the `alecto-devbox` skill's setup section, and ask the user to sign in before the
  plan is approved: sign-ins open a browser, which you can't answer mid-run. A repo devbox
  can't run (not `alecto-legal/alecto`) uses local worktrees for its checks, as before.
- **Resuming:** if the user passed a graph name, or `tg graphs` lists one for this work, go to
  [Resume](#resume).

## Understand first, then don't stop

The user answers questions at the start, not in the middle. A question asked mid-run stalls the
work until the user comes back, so this skill runs in two phases.

### Phase 1: understand, before the plan is approved

This is the time for every question. Be thorough: the run won't ask again.

1. **Read everything first:** the Linear issue, its comments and links, and everything the work
   touches: the code, its tests, the docs and the decisions it rests on. Spawn up to 10 read-only Explore agents on Sonnet at once to do it fast. Ask
   nothing you could find out yourself.
2. **Find the forks ahead.** List the decisions the work is likely to need: design choices, the data model, edge cases, how each criterion is checked. Write
   your recommended answer for each.
3. **Ask them all, in batches.** Use AskUserQuestion, up to 4 questions a call, with your
   recommendation as the first option. Ask too about what only the user knows: history, people, preferences.
   Ask only about outcomes the user cares about, never the mechanics of getting there:
   how something is built, deployed, rendered or sequenced is yours to decide, or to
   leave for a later task.
4. **Agree the limits:** what is in scope, which interfaces must not change, and what may be deployed. The run never crosses these without asking.
5. **Record every answer** with `tg decide "<answer>" --by <user>`, and put it in the brief of
   each task it affects.

Approving the plan is the last question before the run.

### Phase 2: run without asking until the objective is met

Once the user approves the plan, ask nothing until every criterion is ready to sign off. A
question that comes up is a decision: make a [durable decision](#durable-decisions) and carry
on. Check-ins report; they never ask.

What only the user can do is not a question either. Merging a PR, deploying, and anything that needs another person: each is a task owned by the user,
listed in every check-in, while all work that doesn't depend on it carries on.

### Durable decisions

A durable decision records enough for the user to come back later, see why, and change it. Record
it in the graph as a live default, which stands until the user rules on it:

```sh
tg decide --default --by orchestrator --task <ID> "$(cat <<'EOF'
<The decision, in one sentence.>
Inputs: <the facts and their sources, the constraints, and the decisions it rests on (D2)>
Options: A) <option>: <what it gives and costs>. B) <…>. C) <…>
Chose: <letter>, because <the reason that settled it>.
Undo: <what changing it later would cost, and what would make it worth revisiting>
EOF
)"
```

1. **Decide in this order:** the objective and criteria, then the user's rulings, then the brief.
   When options are still close, choose the one that is cheapest to undo.
2. **Record it before acting on it,** then update the briefs it affects.
3. **Report it in one line** in the next check-in: "Decided D7: <the decision>."
4. **Choices inside one task's brief** stay with its agent, as a note on the task. A durable
   decision is one that changes a brief, the plan, a definition, or how a criterion is checked.

The graph panel's Decisions tab highlights every live default. The user reviews them all at the
end, in the [decision review](#decision-review).

### The only reasons to stop

Stop and ask mid-run only when going on would:

1. **Cross a limit the user set:** the scope, an interface that must not change, or a decision the user ruled.
2. **Make the objective wrong:** the work shows it can't be met, or isn't worth meeting.

Even then, keep every unaffected task running, ask once, and give your recommendation.

### Decision review

When every criterion is ready to check, and before asking for sign-off, show the user every live
default from `tg decisions`: its ID, the decision and the reason, one line each. For each one,
the user either:

1. **Keeps it:** `tg rule <D> --by <user>`.
2. **Changes it:** record the new choice with `tg decide "<choice>" --by <user>`, add the tasks it
   needs, and run them before sign-off.

List the "Proposed: …" tasks too, and ask which to run.

## 1. Agree the objective

Work this out with the user in the [understanding phase](#phase-1-understand-before-the-plan-is-approved): read first, then ask in batches, with a recommended answer each time. Don't plan tasks until they have agreed the objective and criteria.

- **Objective:** one sentence on the outcome and for whom, not how it is built. "Customers can
  pay invoices by card" is an objective. "Add a Stripe integration" is a task.
- **Criteria:** each is a fact someone other than its author can check, and it names the check:
  a test, a run on staging, a query, a person looking. Push back on vague ones: "card payments
  work" becomes "a card payment on staging marks the invoice paid and appears in the finance
  export". Aim for 2 to 6 criteria; more usually means two objectives.
- **Out of scope and constraints:** record each with `tg decide "<text>" --by <user>`.

Read them back to the user, then record them. Pick the prefix with the user: short, lowercase,
named for the work.

```sh
<tg> init <graph> --prefix <p>
tg objective "<objective>"
tg criterion add "<criterion>" --by <user>      # C1, C2, …
```

## 2. Plan the tasks

Look at the code first, so the briefs name real files, and search for existing code before
planning anything new, as the repo's rules say.

Size each task to one reviewable commit: one concern, with its own tests. Order tasks that
edit the same functions, or the same generated files such as migrations, lockfiles or route
trees; other overlap is settled by rebasing at merge time.

Write every brief so a fresh agent holding only `tg show <ID>` and the repo could do the task
without asking:

```
Goal: the change, and why, in a sentence or two.
Serves: C1 (and any others).
Context: what exists now; decisions that bind it (D2); what each dep produces that this uses.
Start from: files, functions, tables or screens, by path.
Acceptance: the checks that say it is finished, including the tests to add or change and the
  exact command that runs them.
Out of scope: what a reasonable engineer might do here that they must not.
Model: opus or sonnet, and why in a few words.
Rules: every AGENTS.md, REVIEW.md and conventions doc that governs the files it touches, by
  path. Required: subagents in worktrees do not load folder rules on their own.
```

```sh
tg add "<title>" --dep <p>-01 --brief-file - <<'EOF'
Goal: …
EOF
```

Then slice the tasks into PRs. This is a judgement call: each slice is one logical change a
reviewer can take in at once, that is safe to merge on its own, usually a few tasks and a few
hundred changed lines. Keep tasks that only make sense together in one slice; split what the
repo's rules want shipped apart, such as a migration and the code that relies on it. A slice
whose tasks depend on another slice's stacks on it. Record each slice:

```sh
tg decide "PR slice <n> <name>: <one line on the change>; branch <graph>/<name>; box <graph>-<name>; stacks on <slice or default branch>" --by orchestrator --task <ID> --task <ID>
```

Box names are up to 41 lowercase letters, digits and hyphens: choose the graph name and slice
names so `<graph>-<name>` fits.

Check the plan's width: how many tasks can run at once at the start, and how long the longest
chain of dependencies is. If fewer than 5 can start together, look again for a split or a
dependency you can drop; say what limits it if none exists.

Check that each criterion is served by a task, unless it needs no code. Show the plan and the
slices with `tg list`, `tg graph` and `tg decisions`, and suggest the user watch it in
`<tg> view --graph <graph>` in another terminal. Don't dispatch until they approve it. Once they
do, and the work has a Linear issue, update it: In Progress, the status section, and the "plan
agreed" comment ([Keep Linear up to date](#keep-linear-up-to-date)).

## 3. Dispatch

1. **Slice worktrees:** give each slice its branch in a worktree of its own, created when its
   first task is dispatched, so the user's checkout is never switched:
   `git worktree add ../<repo>-<graph>-<name> -b <graph>/<name> <start>`, where `<start>` is the
   default branch, or the branch of the slice it stacks on. Tasks merge into their slice's
   branch.
2. **Slice boxes:** at the same moment, start the slice's [dev box](#dev-boxes) in the
   background, so it is booted long before the PR needs it.
3. **For each task `tg ready` lists**, while fewer than 15 agents are running (or the user's
   limit) and `python3 <this skill's directory>/tidy.py room` says there is room (exit 0):
   - `tg set <ID> --state in_progress --owner eng-<ID>`, and `tg note <ID> "pace: dispatched"
     --by orchestrator`
   - `tg note <ID> "base <sha>" --by orchestrator`, where `<sha>` is the head of its slice's
     branch. The base lives in the graph so a review or a resume can find it.
   - Spawn the engineer with the Agent tool: `isolation: "worktree"`, `model` from the brief's
     `Model:` line, description `eng <ID>`,
     and the engineer prompt. Keep the agent ID: the fix loop messages the same engineer.

   An agent's worktree branches from the remote's default branch, not from the slice's branch,
   which is why the engineer prompt starts by resetting it to `<base>`.
4. Start the check-in timer if it is not running.

## Dev boxes

Each PR slice gets one dev box, a Compute Engine VM with the whole stack, from the
`alecto-devbox` skill. The laptop edits; the box builds, tests and runs the app. Engineers
never build or run the app locally.

| What | Where |
|---|---|
| The graph, the orchestrator, engineers and reviewers | the laptop |
| Editing and committing a task | the task's local worktree |
| The PR's full checks, a fix task's failing tests, criteria checks against the running app | the slice's box |

1. **Create** it when the slice's first task is dispatched, with Bash `run_in_background`:
   `devbox create --name <graph>-<name> --description "<graph>: <slice's one line>"`. Add
   `--size large` if this repo's checks have run short of memory or time on a default box.
2. **Bring it to the slice's branch** whenever the box needs the latest code: push the slice
   branch (`git -C <slice worktree> push -u origin <graph>/<name>`, with `--force-with-lease`
   after a rebase), then
   `devbox ssh <box> 'git fetch origin && git switch -C <graph>/<name> origin/<graph>/<name> && devbox-refresh'`.
   Pushing the branch opens no PR; that waits for the checks to pass.
3. **Run commands** with `devbox ssh <box> '<command>'`. It starts in the checkout and wakes a
   sleeping box. Before checking the app, run `devbox status <box> --wait`.
4. **Check the app** at `https://app.<box>.boxes.alecto.tech` (API at `api.`, mail at `mail.`).
   Evidence for a criterion, and screenshots for a PR, come from here, as the `alecto-devbox`
   skill's "Test the UI" section says.
5. **Delete** it once its PR is merged or closed: run `devbox delete <box> --dry-run`, and if it
   finds no work GitHub lacks, `devbox delete <box>`. If it does find some, keep the box and list
   it in the next check-in. Never touch a box the graph didn't create.
6. **On a box failure** (it won't create, or `devbox status` shows a ✗ that a `devbox stop` and
   `devbox start` don't clear), record a [durable decision](#durable-decisions) to run that
   slice's checks in its local worktree instead, and only if `tidy.py room --need 4` says there
   is room.

## 4. Check in every 3 minutes

While any engineer, reviewer or workflow is running, or any PR is open, keep a 3-minute timer:
run `sleep 180` with Bash `run_in_background`, and start it again each time it fires. Stop it
when none is.

On each tick:

1. For each active task, read its latest notes (`tg show <ID>`), `git -C <worktree> status --short`
   and `git -C <worktree> log --oneline <base>..`.
2. Report to the user in one short block: a line per active task with its state, its latest
   progress and how long it has run, then what happens next, then decisions made since the last tick, one line each. Report even when little has moved.
   Include the memory line from `tidy.py room`, and act on it as
   [Keep the machine lean](#keep-the-machine-lean) says.
   End with a pace line: agents running out of the limit, tasks ready but not dispatched, and
   tasks waiting for a review. Ready work not dispatched, or a finished task waiting for a
   reviewer, is a fault: fix it on this tick, not the next.
3. **A stalled task**, with no new note, commit or changed file for two ticks: message its
   engineer, "Status?". If the next tick still shows nothing, decide what to do (a fresh agent with the resume prompt, a split, or dropping the task), record it as a [durable decision](#durable-decisions), and report it.
4. Poll each open PR, as in step 6, and put a line per PR in the report.
5. Every tenth tick, or sooner when a trigger in [Review against the objective](#review-against-the-objective)
   fires, run that review.

When an engineer's notification arrives, look at what it left before you act:

- **`review`, with a commit and the acceptance met:** `tg note <ID> "pace: review" --by
  orchestrator`, then review it at once, as in step 5.
- **`blocked`:** read its note. Make a [durable decision](#durable-decisions), update the brief, and message the engineer to go on, or replan.
- **Anything else** (an error, a limit, no state change, a report that contradicts the graph,
  acceptance not met): inspect its worktree, then message the same engineer once to finish or
  explain. If it fails again, make a [durable decision](#durable-decisions): a fresh engineer from a clearer brief, or drop the task.

## 5. Review, fix, merge

Every task is committed by its engineer, then reviewed. Findings become a new fix task, so the
graph records each task as done with its commit, and each fix round as a task of its own.
Keep this rule: **a task is `done` only once its code is merged, or a fix task holds every task
waiting on it.** Otherwise `tg ready` hands out work built on code that isn't merged.

1. **Review:** spawn a reviewer on Opus, never the engineer, with the reviewer prompt, the task, its
   worktree and the range `<base>..<head>`. Keep its agent ID.
2. **No blocking findings:**
   1. If the slice's branch has moved past `<base>`, message the engineer to rebase onto it.
      Record the new head with `tg set <ID> --head <sha>`. If the rebase changed logic, not
      just context lines, review the new range again.
   2. `git -C <slice worktree> merge --ff-only <task branch>`
   3. `tg set <ID> --state done --head <sha>`, note any nits on the task, and
      `tg note <ID> "pace: done" --by orchestrator`.
   4. Free what the task held: `tidy.py stop <its worktree>`, then
      `git worktree remove <its worktree>` once its branch is merged into the slice. Then
      dispatch what `tg ready` now lists. If that was the slice's last task, open its PR, as
      in step 6.
3. **Blocking findings,** in this order:
   1. `tg add "Fix <ID> review findings" --dep <ID> --brief-file -`, with a brief that holds
      each blocking finding (severity, file:line, what is wrong, what would fix it), the nits
      worth fixing, and "Acceptance: each finding fixed or answered with a reason; <ID>'s
      acceptance still passes". Nits alone never make a fix task; note them on the task.
   2. For each task waiting on `<ID>`: `tg dep add <dependent> <fix ID>`.
   3. `tg set <fix ID> --state in_progress --owner eng-<ID>`, and
      `tg note <fix ID> "base <ID's head>" --by orchestrator`.
   4. `tg set <ID> --state done --head <sha>`, and note the review's count of findings.
   5. Message the engineer "Fix task", from prompts.md. When it reports, message the same
      reviewer with the fix's range, `<ID's head>..<fix head>`, and go back to step 2 for the
      fix task.
4. **A disputed finding:** decide it from the code and the brief, as a [durable decision](#durable-decisions).
5. **Fix limit:** after 3 fix tasks in one chain still with blocking findings, make a [durable decision](#durable-decisions): rework the task from a new brief, split it, or drop it.

## 6. Open and babysit the PRs

You push, open PRs, push fixes and reply to reviewers on your own. Never merge a PR, never push
to the default branch, and never force-push without `--force-with-lease`.

**Opening a slice's PR**, once all its tasks are done:

1. Bring the slice's box to its branch, then run the full checks the repo requires before a
   push, once, on the box ([Dev boxes](#dev-boxes)): this is the first time the slice's tests
   run. If they fail, add one fix task per failing area to the slice, with the failing test
   names and output in its brief and the box's name, and dispatch them one at a time, since
   they run their tests on the same box. Come back when they are merged. Then bring the box to the branch and run the checks once more.
2. `gh pr create` with the base it stacks on: the default branch, or the lower slice's branch.
   Write the title and body from the slice's tasks and their briefs, following the repo's PR
   conventions; for a stacked PR, say which PR it stacks on. Give the box's app URL so a
   reviewer can try the change.
3. `tg set <ID> --pr <n>` for each task in the slice.
4. Update Linear, if the work has an issue: the PR in the status section, and a "landed"
   comment.

**Polling**, on every tick, for each open PR: `gh pr view <n> --json state,mergeable,mergeStateStatus,statusCheckRollup,reviewDecision`,
and its unresolved review threads with `gh api graphql` (`reviewThreads` with `isResolved`
and their comments). Something needs handling when:

- a check has failed and is not already being rerun
- a review thread is unresolved and its last comment is not ours
- the PR conflicts with its base

Pending checks need nothing: wait for the next tick.

**Handling a PR:** when it needs handling and no pass is running on it, add a task to record
the round, then run the workflow:

```sh
tg add "Address PR #<n> feedback" --dep <the slice's last task>
tg set <round ID> --state in_progress --owner pr-pass --pr <n>
```

Call the Workflow tool with `scriptPath: "<this skill's directory>/pr-pass.js"` and `args`:
`{ pr, repo, branch, base, worktree, tg, task: <round ID>, items }`. Each item is
`{ id, kind: "check" | "thread" | "conflict", summary, detail }`: for a check, the run's
name and ID; for a thread, its node ID, path, line and comments; for a conflict, the base.
It runs in the background; start the next tick's poll as usual.

When it returns, `tg set <round ID> --state done --head <pushed sha>`. Unresolved items go to
the user in the next check-in, with what the workflow found. If a pass pushed to a slice that
others stack on, rebase each of them onto it in its worktree
(`git -C <worktree> rebase <lower branch>`) and push with `--force-with-lease`; a conflict
there is an item for the next pass.

**When a PR merges**, note it on the slice's tasks. Retarget each PR stacked on it to the
default branch (`gh pr edit <n> --base <default branch>`), rebase its branch onto the default
branch, and push. Stop polling a PR once it is merged or closed. Once merged or closed,
`tidy.py stop` its slice worktree, remove it with `git worktree remove`, and delete its box as
[Dev boxes](#dev-boxes) says. While a PR is open, bring its box to the branch after each push,
so the URL in the PR shows what is in it.

## 7. Meet the criteria

After each merge, check which criteria can now be checked. Run the check the criterion names, or have a subagent run it, on the slice's box, and note the evidence on the graph. When every criterion is ready, run the [decision review](#decision-review), then show the user all the evidence at once and ask them to sign the criteria off. Only the user signs criteria off: record it only after they say yes.

```sh
tg criterion met C<n> --by <user> --evidence "<what showed it>"
```

Then read `tg status`, in this order:

- **Every task is done but criteria are open:** the plan has a gap. Plan tasks for it inside the objective as a [durable decision](#durable-decisions), and run them. Ask only if closing the gap changes the scope.
- **Every criterion is met but tasks remain:** ask the user whether to drop them
  (`tg set <ID> --state dropped`) or finish them.
- **Done, with no task left:** tell the user, list the PRs and their state, and keep
  babysitting the open ones until they merge. If the work has a Linear issue, post the "done" comment, update the
  status section, and ask the user whether to move it to Done.

Then run the [review against the objective](#review-against-the-objective).

## Review against the objective

Work drifts: the user rules on something new, a review turns up a follow-up, a PR grows past its
slice. Step back regularly and check the graph still describes the work, then put what is
missing into it. Keep it short: a review is one pass over the graph, not a new investigation.

**When:** after each merge into a slice or a PR, after the user rules on something that changes
what is built, after a PR feedback round, and otherwise every tenth check-in tick. Skip it when
nothing has changed since the last one.

**How**, in one pass, from what the graph and the PRs already hold:

1. Read `tg status`, `tg decisions` and the notes on tasks finished since the last review.
2. Ask five questions:
   - **Criteria:** is each open criterion served by a task, and checkable now? Which can be
     checked after the latest merge (step 7)?
   - **Drift:** is work being built, or ruled on, that no criterion covers? A ruling that changes
     a counting rule, a new PR, or work that goes past the objective's wording means the
     objective or criteria no longer describe the work.
   - **Loose ends:** which notes, nits, declined findings or "follow-up" remarks name work that
     nobody owns? Which write-ups, docs or PR descriptions now say something untrue?
   - **Next:** what blocks shipping that no task holds: an approval, a merge order, a deploy, a
     sign-off?
   - **Pace:** run `pace.py`. Is ready work waiting, are agents fewer than the work allows, or
     is review the bottleneck? Fix what you can now; keep the rest for the end-of-graph
     proposals in [Pace](#pace).
3. Act on the answers, by size:
   - **Inside the agreed objective and small** (a fix task, a doc or PR description brought up to
     date, a test the review asked for): add it to the graph with a brief and dispatch it as
     usual. Say so in the next check-in.
   - **A change of scope** (a new criterion, a new slice or PR, dropping a task, anything that
     changes what the user will get): add it as a `todo` task titled "Proposed: …", don't dispatch it, and keep it for the decision review.
   - **Something only the user can do** (an approval, a sign-off, a conversation with a person):
     add or update a task owned by the user, and list it.
4. Report at most three suggestions, most important first, each one line with what it unblocks.
   If the review finds nothing, say "objective review: nothing new" and move on.

Favour speed: no subagent for a review unless one question needs a code or data check that
takes more than a few commands. Favour thoroughness where a gap would ship something wrong: a
rule the user changed that the code, docs or criteria have not caught up with.

## Keep Linear up to date

When the work has a Linear issue, keep it up to date. Keep the issue current without turning it into a log: anyone who opens it should see where
the work stands in ten seconds. Every word follows the writing-with-extreme-clarity rules.

1. **State.** Move the issue to In Progress when the user approves the plan, if it isn't already.
   Move it to Done only when the user says yes. Never change any other issue.
2. **Description: one status section, rewritten in place.** Keep a section headed
   `## Orchestrator status` as the last thing in the description. Rewrite that section, and only
   that section, with `save_issue`'s `patch`; never touch the rest of the description. It holds:

   ```
   ## Orchestrator status
   Updated <date>. <One sentence: where things stand.>
   Objective: <the objective>
   1. ✅ or ⬜ <criterion C1>
   2. ✅ or ⬜ <criterion C2>
   Links: <PRs, and the tg view command>
   Next: <the next step, and who it waits on>
   ```

   Rewrite it at each milestone below, not on every check-in.
3. **Comments: critical milestones only,** one comment each, three lines at most:
   1. The plan is agreed: the objective, the criteria, and how many tasks.
   2. The work is blocked on someone other than the user, or a finding changes the plan.
   3. Something lands: a PR opened or merged.
   4. The work is done: the outcome, and where it lives.

   Progress, check-ins, reviews and fix rounds never go to Linear; they stay in the graph.
4. **No new issues** unless the user approves each one.

## Keep the machine lean

Agents share one machine. Running out of memory kills the whole session, orchestrator included,
so memory is checked before work starts and freed as soon as work ends.

```sh
python3 <this skill's directory>/tidy.py room [--need <GB>]   # exit 0: room for one more engineer
python3 <this skill's directory>/tidy.py stop <worktree>...   # end what is still running there
```

1. **Before each dispatch,** run `tidy.py room --need 1`. It wants the engineer's estimate plus
   a 3 GB reserve free, and memory pressure under 10%. With builds and tests on dev boxes, an
   engineer only edits, so 1 GB covers it; use the 2 GB default only for a slice that has fallen
   back to local checks. Reviewers need little memory and don't need the check.
2. **On every check-in tick,** read the same line. When there is no room:
   1. Dispatch nothing new until there is.
   2. Free memory first: `tidy.py stop` every worktree whose task is done or in review, so no
      watcher, dev server or background shell outlives its task.
   3. If free memory is under 2 GB or pressure is over 25%, message the most recently
      dispatched engineer "Pause", and tell the user. Message it "Resume" once there is room.
3. **When a task finishes** (merged, dropped, or replaced by a fix task), `tidy.py stop` its
   worktree. Remove the worktree once its branch is merged: it is disk, and its tooling
   caches can be large.
4. **When the graph is done,** `tidy.py stop` every worktree the graph made, remove those whose
   branches are merged, delete the boxes whose PRs are merged or closed, and list any worktree
   or box left with the reason.
5. **Learn the estimate.** If memory ran short at a count of engineers, record that count for
   this repo and machine in [Pace lessons](#pace-lessons), so the next plan sizes to it.

## Pace

Measure how fast the work moves, and make the skill faster each time it runs.

**The record.** The orchestrator writes three notes per task, `pace: dispatched`, `pace: review`
and `pace: done`, as steps 3 to 5 say. From these, [pace.py](pace.py) reports where the time
went:

```sh
python3 <this skill's directory>/pace.py <absolute path to tg> <graph>
```

It shows wall-clock time, peak and average agents in flight, minutes left idle with ready work
waiting, and each task's wait before dispatch, time working and time in review.

**When the work is done**, after step 7's last sign-off, and at every review against the
objective:

1. Run `pace.py` with `--log` at the end of a graph, so the run joins the history in
   `${XDG_STATE_HOME:-~/.local/state}/tg-orchestrate/pace.jsonl`. Read the last 5 lines of that
   file to see whether pace is improving.
2. Find the 3 biggest losses of time. Typical ones: a plan that was a chain, a limit lower than
   the work allowed, ready work not dispatched, finished work waiting for review, fix rounds
   from briefs that were unclear, the orchestrator doing slow work itself, waiting on the user.
3. For each, propose one change to this skill: the exact text to add or change in SKILL.md or
   prompts.md, and the time it would have saved in this run. Show the proposals to the user
   and ask which to apply.
4. Apply the approved ones by editing the skill's files, and add a one-line lesson to
   [Pace lessons](#pace-lessons) with the date. The skill lives in a git repo: leave the change
   uncommitted and tell the user, unless they ask you to commit it.

Never edit the skill without the user's yes.

## Pace lessons

Lessons from past runs, newest first. Read them before planning; each one is a rule.

- 2026-12-09: Builds, tests and the running app go on one dev box per PR slice, not the
  laptop. This removes the memory limit of about 4 engineers that local checks set.

- 2026-12-06: Tests and repo checks run once per PR, before it is pushed, not after each change.
  Running them per commit cost time and memory and the user didn't want them.
- 2026-12-06: In the alecto repo on the 15 GB laptop, 5 engineers building and testing at once
  ran out of memory and the session was killed. Check `tidy.py room` before every dispatch;
  expect about 4 engineers at a time there, and stop each task's processes when it finishes.
- 2026-12-06: Default to running wide, up to 15 agents. Earlier runs held to 3 and left ready
  work waiting.

## Resume

Subagents from an earlier session are gone; the graph and the worktrees are not.

1. Read `tg status`, `tg list` and `tg decisions` for the slices, and find their worktrees
   with `git worktree list` and their boxes with `devbox list`. Each task's `pr` field names
   its open PR. A box that has slept wakes on the next `devbox ssh`.
2. **A task in `in_progress`:** spawn a new engineer without isolation, since a new worktree
   would start from scratch, using the resume prompt with the worktree and branch from
   `tg show <ID>`.
3. **A task in `review`:** review `<base>..<head>`, taking the base from its notes.
4. **A PR round still `in_progress`:** its workflow is gone. Check what reached the PR, set the
   round `done` or `dropped`, and poll again.
5. Carry on from the step each task is at, and start the check-in timer. Write
   `pace: dispatched` notes for any task you re-dispatch.

## What the user is asked, and when

1. **Before the run:** the objective, the criteria, the limits, the decisions you can see ahead,
   context that isn't written down, and the plan.
2. **During the run:** nothing, except [the only reasons to stop](#the-only-reasons-to-stop).
   PR feedback you can't resolve becomes a durable decision or a task owned by the user.
3. **At the end:** the decision review, the "Proposed: …" tasks, moving the Linear issue to
   Done, the pace proposals, and sign-off.
