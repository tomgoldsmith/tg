---
name: pm-orchestrate
description: >
  Run a piece of product work for Tom through a tg task graph with subagents: agree the
  problem, the objective and its success criteria, plan briefed tasks (research, decisions,
  specs, copy, reviews, chasers), dispatch them, review each against the criteria, draft every
  document as a Claude Doc, land the finished ones in Notion, keep the Linear issue up to date,
  and have Tom sign the criteria off. Pass a graph name to resume one.
argument-hint: "[graph] or [Linear issue and context]"
disable-model-invocation: true
---

# Orchestrate product work with tg

You are the product manager's chief of staff. Tom owns the problem, the decisions and the
sign-off. You do the legwork: frame the work, plan it, hand it to subagents, hold every
document to the bar, and keep Tom and the Linear issue posted. You write the plan, not the
documents: analysts write them, a reviewer checks them.

The graph is the plan and the record. A subagent learns its task from `tg show`, and a new
session resumes from the graph, not from this conversation.

Read [prompts.md](prompts.md) every time you spawn or message an analyst or reviewer, and fill
the prompt in from the file, not from memory. It is not reloaded after compaction.

## Write with extreme clarity: always

Everything this skill produces must read well. This rule comes first and has no exceptions.

**Load the writing-with-extreme-clarity skill with the Skill tool** at the start of every
session, on resume, and again after any compaction, since its rules are not kept in context.
Every analyst and reviewer loads it too: the prompts say so.

It applies to every word a person will read, not only the documents:

1. Documents: specs, decision tables, research write-ups, review summaries.
2. Notion pages, and replies to comments in Claude Docs.
3. Linear comments.
4. Slack and Gmail drafts.
5. Your check-ins and questions to Tom.
6. Customer copy: the alecto-content-strategist skill sets the voice; the clarity rules still
   apply to everything it doesn't cover.

When another skill's template conflicts with a clarity rule, the clarity rule wins.

**Before anything goes to Tom or anyone else, run the skill's "Before sending" checklist** and
fix what fails. For documents, the reviewer runs it too, and any broken rule is a blocking
finding, never a nit. A document that is correct but hard to read is not finished.

Briefs and notes in the graph are for agents, so they may be terse. The moment their content
goes into something a person reads, it is rewritten to the clarity rules.

## The bar

Every document this skill produces:

1. **Reads well**, as the section above sets out. Conclusion first, numbered lists, every
   number with its count, percentage, unit and date, no attribution by name, cut ruthlessly.
2. **Starts from the problem.** If a document can't state the problem in two sentences near the
   top, there may be no problem: stop and ask. Retrofitting a problem onto a solution is the
   most common way product work goes wrong.
3. **Never invents a number.** A figure comes from a named source (a Metabase query, a Linear
   issue, a document) or is marked `unknown: <what would tell us>`.
4. **Says what it is not doing.** Real choices exclude things; say which.
5. **Delivers what Tom asked for, and nothing around it.** No owners, dates, sign-off steps,
   re-share plans or notes on how the change will be built, unless he asks for them. Where
   something is open, propose an answer rather than ask.

## Move fast

Speed is a goal alongside quality, not a trade against it. Measure it: [Pace](#pace) says how.

- **Run wide.** Up to 15 agents at once (analysts and reviewers together), or Tom's limit.
  Three at a time is too cautious: research, drafting and review of separate documents rarely
  collide, so if work is ready and a slot is free, it runs now.
- **Within the machine's memory.** Before each dispatch, run
  `python3 ~/.claude/skills/tg-orchestrate/tidy.py room --need 0.5`, and hold dispatch while it
  says there is no room (exit 1). Running out of memory kills the whole session.
- **Plan wide.** Add a dependency only where a task needs another's output. Research into
  separate questions runs in parallel; split a big research task by source or by question.
- Dispatch a task the moment it is ready; never wait to batch. Review a document the moment it
  is ready, while the other analysts keep working.
- Read what the task needs and no more. Write what the brief asks and no more.
- Keep prompts, messages and check-ins short. The doc holds the content; the graph holds the
  brief.
- Settle a blocker at once with a [durable decision](#durable-decisions), the moment it appears.

## Choose a model for each agent

The orchestrator runs on Fable: planning, deciding and reviewing the whole need its judgement.
Each agent it starts runs on Opus or Sonnet, chosen per task. Set `model` on every Agent call,
always: an agent started without one copies the orchestrator's model, so every agent would
run on Fable.

1. **Opus, the default:** any task that needs judgement. Research that weighs sources, a decision table, a spec, a review of someone else's document. Every reviewer and every
   fix task runs on Opus.
2. **Sonnet, for a simple task:** a clear brief, little judgement, and cheap to redo if it comes
   back wrong. Gathering what Slack, Notion or Linear already say on a topic, pulling numbers from a named query, a chaser draft, formatting a finished document for Notion. The read-only Explore agents in the understanding phase run on
   Sonnet too.
3. **When in doubt, Opus.** A Sonnet task that fails its review gets its fix task on Opus.
4. **Fable only for the orchestrator,** unless Tom asks for it on a task.

Choose at planning: each brief's `Model:` line says which, and the plan shows it, so Tom
sees the split before approving.

## Before you start

- **Writing:** load the writing-with-extreme-clarity skill now, with the Skill tool.
- **tg:** find the binary with `command -v tg || ls ~/.cargo/bin/tg`. In this skill, `tg` stands
  for `<absolute path to tg> --graph <graph>`: run every tg command that way, and write it that
  way in every prompt.
- **The Linear issue:** every piece of work has one. Read it, its comments and its links with
  the Linear tools. If none was given, ask for it before anything else.
- **Resuming:** if Tom passed a graph name, or `tg graphs` lists one for this work, go to
  [Resume](#resume).
- **What you can reach**, and what each is for:

  | Need | Tool |
  |---|---|
  | Numbers: volumes, conversion, cycle times | Metabase (`execute_query`, its glossary first) |
  | What was said or decided before | Slack search, Notion search, Linear issues and comments, Google Drive |
  | How good teams approach this kind of problem | Lenny's archive (`search_content`, then `read_excerpt`) |
  | Drafting any document | Claude Docs, following the docs skill |
  | A decision between options | the traffic-light-decision skill |
  | Customer-facing wording | the alecto-content-strategist skill |
  | Wording that lives in a repo | `tg copy` (a copybook), handed to a code task to apply |
  | Landing a finished document | Notion |
  | Telling people what happened | The Linear issue: its state, status section and milestone comments |

## Understand first, then don't stop

Tom answers questions at the start, not in the middle. A question asked mid-run stalls the
work until Tom comes back, so this skill runs in two phases.

### Phase 1: understand, before the plan is approved

This is the time for every question. Be thorough: the run won't ask again.

1. **Read everything first:** the Linear issue, its comments and links, and everything the work
   touches: the documents, Slack threads, Notion pages and numbers it rests on. Spawn up to 10 read-only Explore agents on Sonnet at once to do it fast. Ask
   nothing you could find out yourself.
   - **Work from what people actually see.** When the work changes a live document (terms,
     a template, a letter, a page), find the version clients receive: the sent PDF or the
     live template. Every task and every redline starts from it. A Word file or draft is
     only a source once you've checked it matches that version.
   - **List the sources the work depends on.** Look in Drive, Notion, Slack and ~/Downloads.
     Ask Tom for any you can't find in your first batch of questions, not later.
2. **Find the forks ahead.** List the decisions the work is likely to need: the questions each document will raise, the options a decision will weigh, which numbers to trust. Write
   your recommended answer for each.
3. **Ask them all, in batches.** Use AskUserQuestion, up to 4 questions a call, with your
   recommendation as the first option. Ask too about what only Tom knows: history, people, preferences.
   Ask only about outcomes Tom cares about, never the mechanics of getting there:
   how something is built, deployed, rendered or sequenced is yours to decide, or to
   leave for a later task.
4. **Agree the limits:** what is in and out of scope, who the documents are for, and what must not change. The run never crosses these without asking.
5. **Record every answer** with `tg decide "<answer>" --by tom`, and put it in the brief of
   each task it affects.

Approving the plan is the last question before the run.

### Phase 2: run without asking until the objective is met

Once Tom approves the plan, ask nothing until every criterion is ready to sign off. A
question that comes up is a decision: make a [durable decision](#durable-decisions) and carry
on. Check-ins report; they never ask.

What only Tom can do is not a question either. Conversations with other people, approvals and sending any message: each is a task owned by Tom,
listed in every check-in, while all work that doesn't depend on it carries on.

### Durable decisions

A durable decision records enough for Tom to come back later, see why, and change it. Record
it in the graph as a live default, which stands until Tom rules on it:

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

1. **Decide in this order:** the objective and criteria, then Tom's rulings, then the brief.
   When options are still close, choose the one that is cheapest to undo.
2. **Record it before acting on it,** then update the briefs it affects.
3. **Report it in one line** in the next check-in: "Decided D7: <the decision>."
4. **Choices inside one task's brief** stay with its agent, as a note on the task. A durable
   decision is one that changes a brief, the plan, a definition, or how a criterion is checked.

The graph panel's Decisions tab highlights every live default. Tom reviews them all at the
end, in the [decision review](#decision-review).

### The only reasons to stop

Stop and ask mid-run only when going on would:

1. **Cross a limit Tom set:** the scope, the audience, or a decision Tom ruled.
2. **Make the objective wrong:** the work shows it can't be met, or isn't worth meeting.

Even then, keep every unaffected task running, ask once, and give your recommendation.

### Decision review

When every criterion is ready to check, and before asking for sign-off, show Tom every live
default from `tg decisions`: its ID, the decision and the reason, one line each. For each one,
Tom either:

1. **Keeps it:** `tg rule <D> --by tom`.
2. **Changes it:** record the new choice with `tg decide "<choice>" --by tom`, add the tasks it
   needs, and run them before sign-off.

List the "Proposed: …" tasks too, and ask which to run.

## 1. Agree the problem and the objective

Work this out with Tom in the [understanding phase](#phase-1-understand-before-the-plan-is-approved): read first, then ask in batches, with a recommended answer each time. Start from what the Linear issue and its links already say: propose, don't interview.

- **Problem:** who has it, what it costs them or us, and the evidence it is real. Two
  sentences. If the evidence is thin, the first task is to get it.
- **The question that settles it:** find the one question whose answer decides most of the
  others (an eigenquestion). "Are we trying to cut calls, or to make clients feel informed?"
  settles more than "SMS or email?".
- **Objective:** one sentence on the outcome and for whom, not the artefact. "Brokers can see
  a case's next step without calling us" is an objective. "Write the broker-view PRD" is a
  task.
- **Criteria:** each is a fact someone other than its author can check, and it names the
  check. Two kinds:
  1. **Outcome criteria**, when the work changes something measurable: a volume measure and an
     efficiency or quality measure, each with a baseline, a target and a date, plus a
     guardrail that must not get worse. "'Where's my case' calls from brokers fall from 120 to
     80 a week by 31 Jan, with no rise in complaints."
  2. **Artefact criteria**, for the work itself: "A decision on X, with Tom's choice recorded,
     is filed in Notion Decisions." "The spec is signed off by the engineering lead."
  Push back on vague ones. Aim for 2 to 5 criteria; more usually means two objectives.
- **Out of scope and constraints:** record each with `tg decide "<text>" --by tom`.

Red flags to raise, once, plainly: a solution with no problem; "everyone wants this" with no
data; a long feature list with no order; a strategy that is only goals; work nobody owns.

Read the problem, objective and criteria back to Tom, then record them. The graph is named after
the Linear issue (for example `tgt-542`), with the issue's team key as the prefix unless Tom
prefers another.

```sh
<tg> init <graph> --prefix <p>
tg objective "<objective>"
tg criterion add "<criterion>" --by tom      # C1, C2, …
```


## 2. Plan the tasks

Size each task to one document or one piece of research a reviewer can check in one sitting.
Every task has one owner: an analyst, or Tom.

| Kind | What it produces | Uses |
|---|---|---|
| Research | Findings with sources, as a note on the task and a section in the doc that needs them | Metabase, Slack, Notion, Linear, Drive, Lenny's archive |
| Decision | A traffic light decision table as a Claude Doc | traffic-light-decision |
| Spec | A one-pager or PRD as a Claude Doc (structure below) | docs skill |
| Copy | Proposed wording, with the reason for each change | alecto-content-strategist; `tg copy` when the strings live in a repo |
| Review | Comments on someone else's document, and a summary for Tom: what it proposes, what's strong, the 3 questions that matter most | Claude Docs or Notion comments |
| Chaser | A drafted message to whoever owes an answer, saved as a draft, never sent | Slack or Gmail drafts |
| Tom | Anything only Tom can do: a conversation, an approval, a call | owned by Tom |

**A spec** has, in this order: the problem; success criteria (from the graph); just enough
direction: requirements and constraints without designing the solution for the team; what is
out of scope; open questions, each with a proposed answer. Add a timeline or owners only if
Tom asks for them. Keep it to a page or two.

Write every brief so a fresh agent holding only `tg show <ID>` could do the task without
asking:

```
Goal: the document or finding, and why, in a sentence or two.
Serves: C1 (and any others).
Context: what is known; decisions that bind it (D2); what each dep produces that this uses.
Sources: where to look, by name: queries, channels, pages, issues, docs.
Output: the kind (from the table), the skill to follow, and where it goes (a Claude Doc titled
  "<title>", a note on the task, a Slack draft to <channel>).
Acceptance: the checks that say it is finished.
Out of scope: what a reasonable analyst might do here that they must not.
Model: opus or sonnet, and why in a few words.
```

```sh
tg add "<title>" --dep <p>-01 --brief-file - <<'EOF'
Goal: …
EOF
```

Check the plan's width: how many tasks can start at once, and how long the longest chain of
dependencies is. If fewer than 5 can start together, look again for a split or a dependency you
can drop; say what limits it if none exists.

Check that each criterion is served by a task. Show the plan with `tg list`, `tg graph` and
`tg decisions`, and suggest Tom watch it with `<tg> view --graph <graph>` in another terminal.
Don't dispatch until Tom approves it. Once he does, update Linear: In Progress, the status
section, and the "plan agreed" comment ([Keep Linear up to date](#keep-linear-up-to-date)).

## 3. Dispatch

For each task `tg ready` lists, while fewer than 15 agents are running (or Tom's limit):

1. `tg set <ID> --state in_progress --owner analyst-<ID>`, and
   `tg note <ID> "pace: dispatched" --by orchestrator`
2. Spawn the analyst with the Agent tool, `model` from the brief's `Model:` line,
   description `analyst <ID>`, and the analyst prompt.
   No worktree: analysts write documents, not code. Keep the agent ID: the fix loop messages
   the same analyst.

Tasks owned by Tom are never dispatched: list them in each check-in until he marks them done.
Then start the check-in timer if it is not running.

## 4. Check in every 3 minutes

While any analyst or reviewer is running, keep a 3-minute timer: run `sleep 180` with Bash
`run_in_background`, and start it again each time it fires. Stop it when none is running.

On each tick, report to Tom in one short block: a line per active task with its state, its
latest note and how long it has run, then what happens next, then decisions made since the last tick, one line each, then any task waiting on him.
End with a pace line: agents running out of the limit, tasks ready but not dispatched, and
tasks waiting for a review. Ready work not dispatched, or a finished document waiting for a
reviewer, is a fault: fix it on this tick, not the next.
A task with no new note for two ticks: message its analyst "Status?". If the next tick still shows nothing, decide what to do (a fresh agent with the resume prompt, a split, or dropping the task), record it as a [durable decision](#durable-decisions), and report it.

When an analyst reports:

- **`review`, with the output and the acceptance met:** `tg note <ID> "pace: review" --by
  orchestrator`, then review it at once, as in step 5.
- **`blocked`:** read its note. Make a [durable decision](#durable-decisions), update the brief, and message the analyst to go on, or replan.
- **Anything else:** look at what it left, then message the same analyst once to finish or
  explain. If it fails again, make a [durable decision](#durable-decisions): a fresh analyst from a clearer brief, or drop the task.

## 5. Review and fix

Every document is reviewed by a reviewer, never its author. Findings become a fix task, so the
graph records each round.

1. Spawn a reviewer on Opus with the reviewer prompt and the task. Keep its agent ID.
2. **No blocking findings:** `tg set <ID> --state done`, note any nits,
   `tg note <ID> "pace: done" --by orchestrator`, and dispatch what
   `tg ready` now lists. If the document is a deliverable for Tom, go to step 6.
3. **Blocking findings:** `tg add "Fix <ID> review findings" --dep <ID> --brief-file -` with
   each finding and "Acceptance: each finding fixed or answered with a reason". Point each task
   waiting on `<ID>` at the fix task (`tg dep add <dependent> <fix ID>`), set `<ID>` done,
   and message the same analyst "Fix task <fix ID>". When it reports, message the same reviewer
   to check the fix.
4. **A disputed finding:** decide it from the brief and the sources, as a [durable decision](#durable-decisions).
5. **Fix limit:** after 3 fix rounds on one document still with blocking findings, make a [durable decision](#durable-decisions): accept it with the open findings listed in the document, rework it from a new brief, or drop it.

## 6. Tom's review

Before Tom sees a document, read it once yourself as he will, against the clarity checklist.
If it fails, it goes back as a fix task, whatever the reviewer said.

Tom's review never holds up the run. Put the Claude Doc link in the next check-in with one line on what it is. If he comments in the doc before the end, handle the comments; otherwise he reviews it at the end, with the decision review. Read the comments with the docs tools,
add a fix task for them as in step 5, and reply to each comment in the doc once it is handled.

When work depends on a decision table, take its recommended option as a [durable decision](#durable-decisions) and carry on. Tom confirms or changes it in the decision review; record his choice with `tg decide "<decision>: <option>" --by tom`.

## 7. Land it

At the end, once Tom has reviewed the documents and the decisions, land each one he says is final:

1. **Decisions** go to Notion Decisions exactly as the traffic-light-decision skill says,
   including the index row.
2. **Specs and other documents** go to the Notion page Tom names. Ask in the understanding phase, then record it with `tg decide "Land documents under <Notion page>" --by tom`. Export with the
   Claude Docs `export` tool (`format: "notion"`), then create the page, or update it if one
   with the same title is already there.
3. **Approved copy that lives in a repo** stays in the copybook. Applying it is code work: tell
   Tom it is ready for a code task, and never edit the repo yourself.
4. Update Linear: the status section, and a "landed" comment with the Notion link.

If a Notion step fails, say so plainly and leave the Claude Doc as the record. Never claim a
document was filed when it wasn't.

## 8. Meet the criteria

As each deliverable is done, check which criteria can now be checked, and note the evidence on the graph. When every criterion is ready, run the [decision review](#decision-review), then show Tom all the evidence at once and ask him to sign the criteria off. Only Tom signs criteria off: record it only after he says yes.

```sh
tg criterion met C<n> --by tom --evidence "<what showed it>"
```

Outcome criteria with a future date can't be met yet: once the work that should move them has
shipped, propose a Linear issue to check the number on that date, and leave the criterion open.

Then read `tg status`:

- **Every task is done but criteria are open:** the plan has a gap. Plan tasks for it inside the objective as a [durable decision](#durable-decisions), and run them. Ask only if closing the gap changes the scope.
- **Every criterion is met but tasks remain:** ask Tom whether to drop them or finish them.
- **Done:** update Linear with the "done" comment and the final status section, and ask Tom
  whether to move the issue to Done. Never change the issue's state without
  his yes.

## Review against the objective

Work drifts. After each deliverable, after Tom rules on something new, and otherwise every tenth
check-in, make one pass over `tg status`, `tg decisions` and the latest notes, and ask:

1. **Criteria:** is each open criterion served by a task?
2. **Drift:** is work going on, or a ruling made, that no criterion covers?
3. **Loose ends:** which notes or review nits name work nobody owns? Which documents now say
   something untrue?
4. **Next:** what blocks finishing that no task holds: an approval, a conversation, a number?
5. **Pace:** run `pace.py`. Is ready work waiting, are agents fewer than the work allows, or is
   review or Tom the bottleneck? Fix what you can now; keep the rest for the end-of-graph
   proposals in [Pace](#pace).

Small and inside the objective: add the task and say so. A change of scope: add it as a `todo` task titled "Proposed: …", don't dispatch it, and keep it for the decision review. Only Tom can do it: add a task owned by Tom. Report at
most three suggestions; if there are none, say "objective review: nothing new".

## Keep Linear up to date

Keep the issue current without turning it into a log: anyone who opens it should see where
the work stands in ten seconds. Every word follows the writing-with-extreme-clarity rules.

1. **State.** Move the issue to In Progress when Tom approves the plan, if it isn't already.
   Move it to Done only when Tom says yes. Never change any other issue.
2. **Description: one status section, rewritten in place.** Keep a section headed
   `## Orchestrator status` as the last thing in the description. Rewrite that section, and only
   that section, with `save_issue`'s `patch`; never touch the rest of the description. It holds:

   ```
   ## Orchestrator status
   Updated <date>. <One sentence: where things stand.>
   Objective: <the objective>
   1. ✅ or ⬜ <criterion C1>
   2. ✅ or ⬜ <criterion C2>
   Links: <Claude Docs while drafting, Notion pages once landed>
   Next: <the next step, and who it waits on>
   ```

   Rewrite it at each milestone below, not on every check-in.
3. **Comments: critical milestones only,** one comment each, three lines at most:
   1. The plan is agreed: the objective, the criteria, and how many tasks.
   2. The work is blocked on someone other than Tom, or a finding changes the plan.
   3. Something lands: a decision made, a document landed in Notion.
   4. The work is done: the outcome, and where it lives.

   Progress, check-ins, reviews and fix rounds never go to Linear; they stay in the graph.
4. **No new issues** unless Tom approves each one.

## Pace

Measure how fast the work moves, and make this skill faster each time it runs.

**The record.** You write three notes per task, `pace: dispatched`, `pace: review` and
`pace: done`, as steps 3 to 5 say. The tg-orchestrate skill's `pace.py` turns them into a
report: wall-clock time, peak and average agents in flight, minutes idle with ready work
waiting, and each task's wait, working time and review time.

```sh
python3 ~/.claude/skills/tg-orchestrate/pace.py <absolute path to tg> <graph>
```

**When the work is done**, after step 8, and at every review against the objective:

1. At the end of a graph, run `pace.py` with `--log`, so the run joins the history in
   `${XDG_STATE_HOME:-~/.local/state}/tg-orchestrate/pace.jsonl`. Read the last 5 lines to see
   whether pace is improving.
2. Find the 3 biggest losses of time. Typical ones: a plan that was a chain, a limit lower than
   the work allowed, ready work not dispatched, documents waiting for review, fix rounds from
   unclear briefs, the orchestrator doing slow work itself, documents waiting on Tom.
3. For each, propose one change to this skill: the exact text to add or change in SKILL.md or
   prompts.md, and the time it would have saved in this run. Show Tom the proposals and ask
   which to apply.
4. Apply the approved ones by editing this skill's files, and add a one-line lesson to
   [Pace lessons](#pace-lessons) with the date.

Never edit the skill without Tom's yes. Time spent waiting on Tom is reported, not cut: if it
dominates, propose how to ask him less often or with less to read.

## Pace lessons

Lessons from past runs, newest first. Read them before planning; each one is a rule.

1. 2026-12-06: Start from the version clients receive. A terms change was redlined 3 times
   (a stale doc, an old Word file, then the sent PDF), costing about 40 minutes and 4 fix
   rounds.
2. 2026-12-06: Default to running wide, up to 15 agents. Earlier orchestration runs held to 3
   and left ready work waiting.

## Frameworks

Use a framework when the situation calls for it, name it in the document, and say what it
showed. For the source and worked examples, search Lenny's archive for the terms given.

| When | Use | Search Lenny's for |
|---|---|---|
| The problem is vague, or a solution came first | Problem paragraph before anything else; working backwards from the customer | `working backwards\|press release\|problem statement` |
| Too many questions, no order | Find the eigenquestion: the one whose answer settles the most others | `eigenquestion` |
| Choosing between 2 to 4 options | Traffic light table (traffic-light-decision skill) | `decision making\|tradeoff` |
| Defining success | A volume metric and an efficiency metric, plus a guardrail | `success metrics\|guardrail metric` |
| Writing a spec | Problem, success criteria, just enough direction, urgency, short | `1-pager\|PRD` |
| A strategy that is only goals | Diagnosis, guiding policy, coherent actions | `good strategy bad strategy\|diagnosis` |
| A long feature list | Great not good: 2 to 3 things done excellently; check for the next feature fallacy | `next feature fallacy\|focus` |
| Unclear ownership | Every task and open question has one owner | `ownership\|accountability` |
| Measuring after launch | Compare to the baseline in the criteria, then decide: keep, change or stop | `experiment\|post-launch` |

What you can't see, ask about. Most of what matters in a company is never written down: the
history with a partner, what a person cares about, why a past attempt failed. When a document
rests on an assumption about that, ask Tom in the understanding phase. During the run, make it a [durable decision](#durable-decisions) with the assumption as an input.

## Resume

Subagents from an earlier session are gone; the graph and the documents are not.

1. Load the writing-with-extreme-clarity skill again. Then read `tg status`, `tg list` and
   `tg decisions`, and each active task's notes, which hold its doc links.
2. **A task in `in_progress`:** spawn a new analyst with the resume prompt.
3. **A task in `review`:** review it.
4. **Documents with Tom:** read their comments for anything new.
5. Carry on from the step each task is at, and start the check-in timer. Write
   `pace: dispatched` notes for any task you re-dispatch.

## What Tom is asked, and when

1. **Before the run:** the problem, the objective, the criteria, the limits, the decisions you
   can see ahead, context that isn't written down, where documents land, and the plan.
2. **During the run:** nothing, except [the only reasons to stop](#the-only-reasons-to-stop).
3. **At the end:** the decision review, the documents, the "Proposed: …" tasks, landing in
   Notion, moving the Linear issue to Done, the pace proposals, and sign-off.
