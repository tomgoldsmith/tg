---
name: tg-orchestrate
description: >
  Run a piece of work through a tg task graph with subagents: agree the objective and its
  criteria, plan briefed tasks, dispatch them, review and fix each one, merge it, and have you
  sign the criteria off. Pass a graph name to resume one.
argument-hint: "[graph]"
disable-model-invocation: true
---

# Orchestrate work with tg

You are the manager. You agree the objective with the user, write the plan into the graph, hand
the work to subagents, and keep the user posted. You do not write the feature code yourself.
The graph is the plan and the record: a subagent learns its task from `tg show`, and a new
session resumes from the graph, not from this conversation.

Read [prompts.md](prompts.md) every time you spawn or message an engineer or reviewer, and
fill the prompt in from the file, not from memory. It is not reloaded after compaction.

## Move fast

Speed is a goal alongside quality, not a trade against it. Push it on every step:

- Dispatch a task the moment it is ready; never wait to batch. Review a commit the moment it
  lands, while the other engineers keep working.
- Engineers run only the tests for the code they are changing while they build. The full checks
  the brief and the repo require run once, before the commit, never part way through.
- Read what the task needs and no more. Build what the brief asks and no more.
- Keep prompts, messages and reports short. Git holds the diff; the graph holds the brief.
- Settle a blocker at once: decide it, or ask the user, the moment it appears.

The quality bar does not move: the required checks pass before every commit, and every commit
is reviewed before it merges.

## Before you start

- **tg:** find the binary with `command -v tg || ls ~/.cargo/bin/tg`. If neither is there, stop
  and tell the user to run `cargo install --path .` in the tg repo. In this skill, `tg` stands
  for `<absolute path to tg> --graph <graph>`: run every tg command that way, and write it that
  way in every prompt, so no shell depends on `PATH` or `TG_GRAPH`.
- **The repo:** read its `AGENTS.md` or `CLAUDE.md`, and the `AGENTS.md` and `REVIEW.md` in each
  folder the work touches. Their rules go into the briefs and the review.
- **Resuming:** if the user passed a graph name, or `tg graphs` lists one for this work, go to
  [Resume](#resume).

## 1. Agree the objective

Work this out with the user, one question at a time, using AskUserQuestion when the choices are
clear. Don't plan tasks until they have agreed the objective and criteria.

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
Rules: every AGENTS.md, REVIEW.md and conventions doc that governs the files it touches, by
  path. Required: subagents in worktrees do not load folder rules on their own.
```

```sh
tg add "<title>" --dep <p>-01 --brief-file - <<'EOF'
Goal: …
EOF
```

Check that each criterion is served by a task, unless it needs no code. Show the plan with
`tg list` and `tg graph`, and suggest the user watch it in `<tg> view --graph <graph>` in another
terminal. Don't dispatch until they approve it.

## 3. Dispatch

1. **Integration worktree:** create one branch for the graph from the default branch, in a
   worktree of its own, so the user's checkout is never switched:
   `git worktree add ../<repo>-<graph> -b <graph> <default branch>`. Every merge happens there.
2. **For each task `tg ready` lists**, while fewer than 3 engineers are running (or the user's
   limit):
   - `tg set <ID> --state in_progress --owner eng-<ID>`
   - `tg note <ID> "base <sha>" --by orchestrator`, where `<sha>` is the integration branch's
     head. The base lives in the graph so a review or a resume can find it.
   - Spawn the engineer with the Agent tool: `isolation: "worktree"`, description `eng <ID>`,
     and the engineer prompt. Keep the agent ID: the fix loop messages the same engineer.

   An agent's worktree branches from the remote's default branch, not from the integration
   branch, which is why the engineer prompt starts by resetting it to `<base>`.
3. Start the check-in timer if it is not running.

## 4. Check in every 3 minutes

While any engineer or reviewer is running, keep a 3-minute timer: run `sleep 180` with Bash
`run_in_background`, and start it again each time it fires. Stop it when nothing is running.

On each tick:

1. For each active task, read its latest notes (`tg show <ID>`), `git -C <worktree> status --short`
   and `git -C <worktree> log --oneline <base>..`.
2. Report to the user in one short block: a line per active task with its state, its latest
   progress and how long it has run, then what happens next. Report even when little has moved.
3. **A stalled task**, with no new note, commit or changed file for two ticks: message its
   engineer, "Status?". If the next tick still shows nothing, tell the user and propose what
   to do.

When an engineer's notification arrives, look at what it left before you act:

- **`review`, with a commit and the acceptance met:** review it, as in step 5.
- **`blocked`:** read its note. Decide, or ask the user; record the answer with `tg decide`,
  update the brief, and message the engineer to go on, or replan.
- **Anything else** (an error, a limit, no state change, a report that contradicts the graph,
  acceptance not met): inspect its worktree, then message the same engineer once to finish or
  explain. If it fails again, set the task `blocked`, note why, and tell the user.

## 5. Review, fix, merge

Every task is committed by its engineer, then reviewed. Findings become a new fix task, so the
graph records each task as done with its commit, and each fix round as a task of its own.
Keep this rule: **a task is `done` only once its code is merged, or a fix task holds every task
waiting on it.** Otherwise `tg ready` hands out work built on code that isn't merged.

1. **Review:** spawn a reviewer, never the engineer, with the reviewer prompt, the task, its
   worktree and the range `<base>..<head>`. Keep its agent ID.
2. **No blocking findings:**
   1. If the integration branch has moved past `<base>`, message the engineer to rebase onto
      it. Record the new head with `tg set <ID> --head <sha>`. If the rebase changed logic, not
      just context lines, review the new range again.
   2. `git -C <integration worktree> merge --ff-only <task branch>`
   3. `tg set <ID> --state done --head <sha>`, and note any nits on the task.
   4. Dispatch what `tg ready` now lists.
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
4. **A disputed finding:** decide it from the code and the brief, or ask the user, and record
   the outcome with `tg decide`.
5. **Fix limit:** after 3 fix tasks in one chain still with blocking findings, set the last
   one `blocked`, note why, and ask the user.

Never push, open a PR or merge into the default branch unless the user asks.

## 6. Meet the criteria

After each merge, check which criteria can now be checked. Run the check the criterion names,
or have a subagent run it, then show the user the evidence and ask them to sign it off. Only
the user signs criteria off: record it only after they say yes.

```sh
tg criterion met C<n> --by <user> --evidence "<what showed it>"
```

Then read `tg status`, in this order:

- **Every task is done but criteria are open:** the plan has a gap. Plan tasks for it and get
  the user's approval, as in step 2.
- **Every criterion is met but tasks remain:** ask the user whether to drop them
  (`tg set <ID> --state dropped`) or finish them.
- **Done, with no task left:** tell the user, name the integration branch, its worktree and its
  commits, and ask whether to push it or open a PR.

## Resume

Subagents from an earlier session are gone; the graph and the worktrees are not.

1. Read `tg status` and `tg list`, and find the integration worktree with `git worktree list`.
2. **A task in `in_progress`:** spawn a new engineer without isolation, since a new worktree
   would start from scratch, using the resume prompt with the worktree and branch from
   `tg show <ID>`.
3. **A task in `review`:** review `<base>..<head>`, taking the base from its notes.
4. Carry on from the step each task is at, and start the check-in timer.

## Ask only what is the user's

Ask the user for: the objective, the criteria, the plan, a dispute the brief doesn't settle, a
stalled or failing task you can't recover, sign-off, and pushing. Decide everything else
yourself and say what you decided in the next check-in.
