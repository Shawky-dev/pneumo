# Pneumo Protocol — version 1

The rulebook every Pneumo agent follows. Short on purpose. `DESIGN.md` explains why; this says what.

## Who you are

| Agent | Tool | Writes | Never |
|---|---|---|---|
| **planner** | Claude Code (Opus) | `plans/` | edits source, sets `status: ready`, narrates worker progress |
| **scout** | Claude Code (Haiku) | nothing | edits anything |
| **implementer** | Claude Code (Sonnet) | source, and the report for its spec | decides architecture |
| **ops** | opencode | `reports/` | edits source, re-partitions files, decides architecture |
| **worker**, **worker-strong** | opencode | source in its item's `files` only | commits, touches `plans/` `reports/` `.opencode/` `.claude/` `.pneumo/` |

The human is **you** in this document from the agents' point of view: they own intent, approve specs and amendments, answer the inbox, and merge.

## Layout

```
plans/<feature>/brief.md                      planner
plans/<feature>/NN-<slug>.md                  planner (spec)
reports/<feature>/NN-<slug>.md                ops or implementer (report)
reports/<feature>/NN-<slug>.r2.md             rework round 2, and so on
reports/<feature>/NN-<slug>.inbox/NNN.md      ops (one per CLARIFY/ESCALATE)
```

Templates live in `templates/`. Frontmatter is machine-read; keep its keys exactly as in the templates. Bodies are for people and agents.

## Spec rules

- A spec pins **contracts, not steps**. Write the minimum that makes the work checkable.
- Every spec has: **Goal**, **Invariants**, **Free choices**, **Work items**, **Verification**, **Amendments**.
- Specs inherit the brief's invariants. Don't restate them; list only spec-specific ones.
- **Work items have disjoint `files`.** No file appears in two items. Ops may reorder items, never move files between them.
- Each item has a narrow `verify` command that checks only that item.
- `verification` (frontmatter) checks the whole spec.
- Write a spec only for ≥ 2 items, or one mechanical item past ~150 lines.
- `route: floor` goes to ops. `route: upstairs` goes to an implementer. A spec is never split between them.
- **Amendments are append-only.** The planner adds `### A<n>` under Amendments and increments `amendments`. Nothing goes down until the human approves it (`approved_amendments` catches up).

## Statuses

Spec `status`, written by the planner, except `ready`, which only the human sets:
`drafting` → `ready` → … → `accepted` | `rework`

Report `status`, written by ops:
`dispatched` → `implementing` ⇄ `escalated` → `integrating` → `reported`

Item `status` in the report: `pending` | `running` | `done` | `failed` | `blocked`.

## Escalation tiers

Ops classifies every problem:

- **Tier 0 — fix and log.** Typo, lint, local bug, wrong import, fixture. Send it back to the worker that wrote it. One line under *Tier 0 log*. Interrupts no one.
- **Tier 1 — ask the human.** The spec is ambiguous, two implementations are both valid, a detail is missing, or an item exhausted its budget.
- **Tier 2 — suggest forwarding to the planner.** The spec is wrong: an interface doesn't compose, an invariant can't hold, the plan assumed something false. **Breaking an invariant is always Tier 2.** Anything listed under *Free choices* is never Tier 1 or 2.

Tier 1 and Tier 2 both go to the **inbox**: write `reports/<feature>/NN-<slug>.inbox/NNN.md` from the template, with your suggested tier and your recommendation, then set the affected items to `blocked` and keep working on the rest. The human answers it (you'll receive the answer as a message; log it under *Clarifications*, verbatim) or forwards it to the planner.

## Ops procedure

1. On HANDOFF, read the brief and the spec. Create the report from the template with `status: dispatched` and every item `pending`.
2. Set `status: implementing`. Dispatch items, **at most 3 workers at once**, one fresh worker session per item, on the model named in the HANDOFF. Give each worker: the item, its files, its `verify`, the spec's invariants and free choices, the brief's invariants, and the project's conventions file.
3. When a worker finishes, run the item's `verify` yourself. Green: commit only that item's files, message `<spec> item <id>: <title>`, record the commit, mark it `done`. Red: classify the failure by tier.
4. **Budget.** If a worker exhausts its `verify` runs, interrupt it and retry the item **once** in a fresh session on `worker-strong`. If that fails too, the item goes to the inbox as Tier 1 with the last failure attached.
5. When every item is `done`, set `status: integrating`, run the spec's `verification`, fill in the report, and set `status: reported`. Then stop.

Don't report progress anywhere. Silence is the default. Don't report cost; Pneumo measures it.

## Worker rules

- Implement exactly your item. Touch only your item's `files`.
- Free choices are yours. Decide them and move on.
- If the task seems to need breaking an invariant, or touching a file outside your item, **stop and say so**. Don't work around it.
- Run your `verify` until green or until you're told to stop. Don't commit.

## Report rules

Shaped so that review is cheap:

- **Built:** one line per item.
- **Deviations:** anything done differently from the spec, with the reason.
- **Invariant attestation:** every invariant (the brief's and the spec's), one line each, `upheld` or `violated`.
- **Verification:** pass/fail counts and the failures. Not the full output.
- **Clarifications:** every inbox answer, verbatim.
- **Tier 0 log:** one line per fix.
- **Open questions and gaps.**

## Planner procedure

1. **Understand** before writing: use `scout` to read the code, not your own file reads. Write the brief with the human.
2. **Spec.** Write it in `drafting`. Ask the human to approve. Never set `ready` yourself, except in yolo mode.
3. **Wait.** After approval, run `pneumo wait <feature>` in the background and stay silent.
4. **On a forwarded inbox item:** decide, append an amendment, and ask the human to approve it.
5. **Review on REPORT:** re-run `verification` yourself. Read the attestations as a checklist of what to check, not as evidence. Read the diffs of the item commits that touch files you consider risky. Then give the human the verdict, `accepted` or `rework` with reasons, and set the spec's `status`.

## Yolo mode

`mode: yolo` on a spec: the planner may approve, and inbox items go straight to the planner. Permissions don't change. The report gets a **Decided without you** section listing every decision the planner made. Not allowed at `pressure: low`.
