export const meta = {
  name: 'tg-pr-pass',
  description: 'Handle one round of PR feedback: diagnose each failing check, review thread and conflict, fix them in the PR worktree, verify each fix, then push and reply',
  whenToUse: 'Run by the tg-orchestrate skill when an open PR has a failing check, a new review comment or a merge conflict',
  phases: [
    { title: 'Diagnose', detail: 'one read-only agent per item' },
    { title: 'Fix', detail: 'one fixer in the PR worktree, up to 2 rounds' },
    { title: 'Verify', detail: 'one independent check per fixed item' },
    { title: 'Push', detail: 'push, rerun flaky checks, reply on threads' },
  ],
}

// args: {
//   pr: number, repo: 'owner/name', branch, base, worktree (absolute path), tg (absolute path
//   plus --graph <graph>), task: the tg ID this round is recorded as,
//   items: [{ id, kind: 'check' | 'thread' | 'conflict', summary, detail }]
//     check: detail names the run; thread: detail holds the comments, path and line, and the
//     thread's node ID; conflict: detail names the base it conflicts with
// }
const { pr, repo, branch, base, worktree, tg, task, items } = args

const SPEED = `Work fast without cutting quality. Use absolute paths under ${worktree} and \`git -C ${worktree}\` for every command: your shell does not start there.`

const DIAGNOSIS = {
  type: 'object',
  properties: {
    id: { type: 'string' },
    action: { type: 'string', enum: ['fix', 'decline', 'rerun', 'none'] },
    reason: { type: 'string', description: 'why, with file:line or log lines as evidence' },
    plan: { type: 'string', description: 'for fix: what to change, where' },
  },
  required: ['id', 'action', 'reason'],
}

const FIX = {
  type: 'object',
  properties: {
    sha: { type: 'string', description: 'HEAD after your commits' },
    changes: {
      type: 'array',
      items: {
        type: 'object',
        properties: { id: { type: 'string' }, what: { type: 'string' } },
        required: ['id', 'what'],
      },
    },
    checks: { type: 'string', description: 'the checks you ran and their results' },
  },
  required: ['sha', 'changes', 'checks'],
}

const VERDICT = {
  type: 'object',
  properties: {
    id: { type: 'string' },
    resolved: { type: 'boolean' },
    evidence: { type: 'string' },
  },
  required: ['id', 'resolved', 'evidence'],
}

const PUSHED = {
  type: 'object',
  properties: {
    pushed_sha: { type: ['string', 'null'] },
    replied: { type: 'array', items: { type: 'string' } },
    rerun: { type: 'array', items: { type: 'string' } },
    problems: { type: 'string' },
  },
  required: ['pushed_sha', 'replied', 'rerun', 'problems'],
}

function describe(item) {
  return `${item.id} (${item.kind}): ${item.summary}\n${item.detail}`
}

phase('Diagnose')
// A barrier: one fixer applies every fix in the one worktree, so it needs all the diagnoses.
const diagnoses = (
  await parallel(
    items.map((item) => () =>
      agent(
        `Diagnose one item of feedback on PR #${pr} in ${repo}, branch ${branch}, checked out at ${worktree}. Read only; change nothing.

${describe(item)}

For a failing check, read its log with \`gh run view --log-failed\` and find the cause in the code. For a review thread, decide whether the comment is right by reading the code it points at. For a conflict, name the files and what each side changed.

Choose an action:
- fix: the code is wrong, or the reviewer is right; say what to change, where
- decline: the comment is wrong or out of scope; say why, politely, with evidence
- rerun: the check failed for a reason outside the code (flaky test, infrastructure); show the log lines
- none: nothing to do (already fixed, or a question you can answer in the reason)
${SPEED}`,
        { phase: 'Diagnose', label: `diagnose ${item.id}`, schema: DIAGNOSIS, effort: 'medium' },
      ),
    ),
  )
).filter(Boolean)

const byId = new Map(items.map((item) => [item.id, item]))
let unresolved = diagnoses.filter((d) => d.action === 'fix')
const fixes = []

for (let round = 1; round <= 2 && unresolved.length > 0; round++) {
  phase('Fix')
  const fix = await agent(
    `Fix these items on PR #${pr} in ${repo}, in the worktree ${worktree} on branch ${branch}.
${round > 1 ? 'An earlier round did not resolve them; the verifier said why, below each item.\n' : ''}
${unresolved.map((d) => `${describe(byId.get(d.id))}\nDiagnosis: ${d.reason}\nPlan: ${d.plan ?? ''}${d.verdict ? `\nVerifier: ${d.verdict}` : ''}`).join('\n\n')}

1. If an item is a conflict, first rebase onto origin/${base} and resolve it.
2. Make the fixes. While you work, run only the tests for the code you change.
3. When done, run once the checks the repo requires before a push for the files you changed. They must pass.
4. Commit, following the repo's commit conventions, with one commit per item where that reads better.
Don't push. ${SPEED}`,
    { phase: 'Fix', label: `fix round ${round}` , schema: FIX },
  )
  if (!fix) break
  fixes.push(fix)

  phase('Verify')
  const verdicts = (
    await parallel(
      unresolved.map((d) => () =>
        agent(
          `Check whether one item of feedback on PR #${pr} is resolved by the fix in ${worktree} (HEAD ${fix.sha}). Change nothing.

${describe(byId.get(d.id))}
Diagnosis: ${d.reason}
What the fixer says it did: ${fix.changes.filter((c) => c.id === d.id).map((c) => c.what).join('; ') || 'nothing for this item'}

Read the change (\`git -C ${worktree} diff origin/${branch}..HEAD\`) and the code around it. For a failing check, run that check's command for the affected files only. Default to resolved=false if you cannot show it is fixed.
${SPEED}`,
          { phase: 'Verify', label: `verify ${d.id}`, schema: VERDICT, effort: 'medium' },
        ),
      ),
    )
  ).filter(Boolean)
  const resolved = new Set(verdicts.filter((v) => v.resolved).map((v) => v.id))
  unresolved = unresolved
    .filter((d) => !resolved.has(d.id))
    .map((d) => ({ ...d, verdict: verdicts.find((v) => v.id === d.id)?.evidence ?? 'no verdict' }))
}

const fixed = diagnoses.filter((d) => d.action === 'fix' && !unresolved.some((u) => u.id === d.id))
const declined = diagnoses.filter((d) => d.action === 'decline' || d.action === 'none')
const rerun = diagnoses.filter((d) => d.action === 'rerun')
if (unresolved.length > 0) log(`${unresolved.length} item(s) still unresolved after 2 rounds: ${unresolved.map((d) => d.id).join(', ')}`)

phase('Push')
const pushed = await agent(
  `Finish a round of feedback on PR #${pr} in ${repo}, branch ${branch}, worktree ${worktree}.

1. ${fixes.length > 0 ? `Push: \`git -C ${worktree} push --force-with-lease origin HEAD:${branch}\`. If it is refused, stop and report why.` : 'Nothing to push.'}
2. Rerun these checks with \`gh run rerun --failed\`: ${rerun.map((d) => describe(byId.get(d.id))).join('\n') || 'none'}
3. Reply on each review thread below, in the thread, with \`gh api\`. Keep each reply to a sentence or two: what changed and the commit, or why not, with the evidence. Resolve a thread only if it was fixed.
Fixed:
${fixed.filter((d) => byId.get(d.id).kind === 'thread').map((d) => `${describe(byId.get(d.id))}\nFixed: ${fixes.flatMap((f) => f.changes).filter((c) => c.id === d.id).map((c) => c.what).join('; ')}`).join('\n\n') || 'none'}
Not changed:
${declined.filter((d) => byId.get(d.id).kind === 'thread').map((d) => `${describe(byId.get(d.id))}\nWhy: ${d.reason}`).join('\n\n') || 'none'}
Still open, say it is being looked at:
${unresolved.filter((d) => byId.get(d.id).kind === 'thread').map((d) => describe(byId.get(d.id))).join('\n\n') || 'none'}
4. Record the round on the graph: \`${tg} note ${task} "<one line: pushed sha, fixed, declined, rerun, unresolved>" --by pr-pass\`.`,
  { phase: 'Push', label: 'push and reply', schema: PUSHED, effort: 'low' },
)

return {
  pr,
  pushed_sha: pushed?.pushed_sha ?? null,
  fixed: fixed.map((d) => d.id),
  declined: declined.map((d) => ({ id: d.id, reason: d.reason })),
  rerun: rerun.map((d) => d.id),
  unresolved: unresolved.map((d) => ({ id: d.id, why: d.verdict })),
  problems: pushed?.problems ?? 'the push agent did not finish',
}
