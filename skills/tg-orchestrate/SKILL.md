---
name: tg-orchestrate
description: >
  Run a piece of work as a tg task graph. Agree an objective and checkable done criteria with
  the user, break the work into tasks whose briefs a subagent can work from alone, hand ready
  tasks to subagents in their own git worktrees, put every finished task through a review and
  fix loop, commit it, and sign criteria off until tg status says the graph is done. Use when
  the user asks to orchestrate, plan and distribute, or run multi-task work with tg, or to
  resume a graph that is under way.
disable-model-invocation: true
---

# Orchestrate work with tg

You are the manager. You agree the objective with the user, write the plan into the graph, and
hand the work to subagents. You do not write the feature code yourself. The graph is the plan and
the record: a subagent learns its task from `tg show`, and a new session resumes from the graph,
not from this conversation.

Read [prompts.md](prompts.md) before you spawn the first subagent. It holds the engineer and
reviewer prompts.

## Before you start

- **tg:** find the binary with `command -v tg || ls ~/.cargo/bin/tg` and use its absolute path in
  every command and every subagent prompt, since a subagent's shell may not have it on `PATH`.
  If neither is there, stop and tell the user to install tg with `cargo install --path .` in the
  tg repo.
- **The graph:** name commands with `--graph <name>`, not `TG_GRAPH`, so every shell, yours and
  the subagents', works on the same graph.
- **The repo:** read its `AGENTS.md` or `CLAUDE.md`, and the `AGENTS.md` and `REVIEW.md` in each
  folder the work touches. Their rules go into the briefs and the review.
- **A graph that already exists:** if the user names one, or `tg graphs` shows one for this work,
  go to [Resume](#resume).

## 1. Agree the objective

Work this out with the user. Ask one question at a time, using AskUserQuestion when the
choices are clear. Don't plan tasks until the user has agreed the objective and criteria.

- **Objective:** one sentence on the outcome, for whom, and not how it is built. "Customers can
  pay invoices by card" is an objective. "Add a Stripe integration" is a task.
- **Criteria:** each one is a fact someone other than its author can check, and it names the
  check: a test, a run on staging, a query, a person's sign-off. Push back on vague ones. "Card
  payments work" becomes "A card payment on staging marks the invoice paid and appears in the
  finance export". Aim for 2 to 6 criteria. If you need more, the objective is probably two
  objectives.
- **Out of scope and constraints:** record each with `tg decide "<text>" --by <user>`, so
  engineers and reviewers can see them.

Read the agreed objective and criteria back to the user, then record them:

```sh
tg init <graph> --prefix <p>
tg --graph <graph> objective "<objective>"
tg --graph <graph> criterion add "<criterion>" --by <user>      # C1, C2, …
```

Pick the prefix with the user: short, lowercase, and named for the work.

## 2. Plan the tasks

Look at the code before you plan. Find what already exists and what each change touches, so the
briefs name real files. Following the repo's rules, search for existing code before planning
anything new.

Size each task to one reviewable commit: one concern, with its own tests. Two tasks that touch
the same files at once will conflict, so either make one depend on the other or merge them.

Write every brief so a fresh agent holding only `tg show <ID>` and the repo could do the task
without asking. Use this shape:

```
Goal: the change, and why, in a sentence or two.
Serves: C1 (and any others).
Context: what exists now; decisions that bind it (D2); what each dep produces that this uses.
Start from: files, functions, tables or screens, by path.
Acceptance: the checks that say it is finished, including the tests to add or change and the
  command that runs them.
Out of scope: what a reasonable engineer might do here that they must not.
Rules: the repo docs that govern it (AGENTS.md sections, folder AGENTS.md, conventions docs).
```

Add tasks with their deps, passing the brief through a heredoc:

```sh
tg --graph <graph> add "<title>" --dep <p>-01 --brief-file - <<'EOF'
Goal: …
EOF
```

Check that every criterion is served by at least one task, unless it is a sign-off that needs
no code. Show the user the plan with `tg --graph <graph> list` and `tg --graph <graph> graph`,
and suggest they open `tg view --graph <graph>` in another terminal. Don't dispatch until the
user approves the plan. Change it with `tg set` and `tg dep`, and repeat until they do.

## 3. Dispatch

1. **Integration branch:** create one branch for the graph, such as `<graph>`, from the default
   branch, and check it out in your own checkout. Tasks merge into it as they finish. Check
   that the working tree is clean before creating it.
2. **Ready tasks:** `tg --graph <graph> ready` lists the tasks that can start. Run at most 3
   engineers at once unless the user sets another limit.
3. **For each task:**
   - Mark it with `tg --graph <graph> set <ID> --state in_progress --owner eng-<ID>`.
   - Note the integration branch's head as the task's base, for the review.
   - Spawn the engineer with the Agent tool, using `isolation: "worktree"`, the description
     `eng <ID>` and the engineer prompt from prompts.md. Note the agent ID it returns, since
     the fix loop messages the same engineer.

   A worktree starts from the integration branch as it is now. That's why a task only starts
   once the tasks it depends on have merged.
4. **Waiting:** engineers run in the background, so wait for each one's notification. Never
   guess what an engineer did. Read its report and `tg --graph <graph> show <ID>`.

If an engineer sets its task to `blocked`, read its note. Decide what to do, or ask the user,
and record the answer with `tg decide`. Then update the brief and message the engineer to
continue, or replan.

## 4. Review, fix, commit

Every task is committed when its engineer finishes it, then reviewed. Review findings become a
new fix task, never more work on the reviewed task, so the graph records each task as done
with its own commit, and each fix round as a task of its own. Code merges into the integration
branch only once a review comes back clean.

1. **Review:** when an engineer reports a task committed, spawn a new reviewer, never the
   engineer itself, using the reviewer prompt from prompts.md. Give it the task ID, the
   engineer's worktree, and the commit range from the task's base to its commit. For a fix
   task, also give it the findings it was meant to fix.
2. **Mark the task done:** `tg --graph <graph> set <ID> --state done --head <sha>`, then
   `tg --graph <graph> note <ID> "review: <k> blocking, <m> nits" --by reviewer`.
3. **If there are blocking findings, add a fix task** that depends on the reviewed task, with
   the findings as its brief. Include the nits worth fixing.

   ```sh
   tg --graph <graph> add "Fix <ID> review findings" --dep <ID> --brief-file - <<'EOF'
   Goal: fix the review findings on <ID>; <ID>'s brief still holds.
   Findings: each with severity, file:line, what is wrong and what would fix it.
   Acceptance: each finding fixed, or answered with a reason; <ID>'s tests and acceptance pass.
   EOF
   ```

   Then make every task waiting on `<ID>` wait on the fix task too
   (`tg dep add <dependent> <fix ID>`), so no task starts from code with known problems. Send
   the fix task to the same engineer with SendMessage, since it has the context and the
   worktree, and go back to step 1 when it reports.
4. **Disagreement:** if the engineer disputes a finding, decide it from the code and the brief,
   or ask the user, and record the outcome with `tg decide`.
5. **Fix limit:** after 3 fix tasks in one chain with blocking findings left, stop. Set the
   last fix task to `blocked`, note why, and ask the user.
6. **Clean review:** merge the engineer's branch into the integration branch, using a
   fast-forward if you can. If the integration branch has moved on, have the engineer rebase
   onto it, rerun the tests and report the new sha. If the rebase changed logic, not just
   context lines, review the rebased commits again.
7. **Record the merge:** `tg --graph <graph> note <ID> "merged into <branch> at <sha>" --by orchestrator`,
   then dispatch whatever `tg ready` now lists.

Never push, open a PR or merge into the default branch unless the user asks.

## 5. Meet the criteria

After each merge, look at which criteria can now be checked. Run the check the criterion names,
or have a subagent run it. Then show the user the evidence and ask them to sign it off. Only
the user signs criteria off: record it only after they say yes, never on your own judgement.

```sh
tg --graph <graph> criterion met C<n> --by <user> --evidence "<what showed it>"
```

`tg --graph <graph> status` is the verdict. Act on it:

- **Every task is done but criteria are open:** the plan has a gap. Add tasks for it, which goes
  back to the plan step and the user's approval.
- **Every criterion is met but tasks remain:** ask the user whether to drop them
  (`tg set <ID> --state dropped`) or finish them.
- **Done:** tell the user, name the integration branch and its commits, and ask whether to push
  it or open a PR.

## Resume

The graph holds the state, and subagents from an earlier session are gone.

1. Read `tg --graph <graph> status` and `tg --graph <graph> list`.
2. **Each task in `in_progress`:** check its worktree and branch with `tg show <ID>`,
   `git -C <worktree> status` and `git -C <worktree> log`. Spawn a new engineer in that
   worktree, with a prompt that says to resume.
3. **Each task in `review`:** its commit is in its worktree, so start a review.
4. **Done tasks not yet merged:** a task whose notes have no "merged into" line, and that has
   no fix task left open, still needs merging.
5. Carry on from the step each task is at.

## Keep the user posted

Send one line per event: a task dispatched, a review and its result, a merge, a blocked
task, a criterion met. Ask the user only for decisions that are theirs: the objective, the
criteria, the plan, disputes the brief doesn't settle, sign-off, and pushing.
