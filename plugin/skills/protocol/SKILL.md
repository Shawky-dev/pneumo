---
name: protocol
description: The Pneumo protocol — roles, tracker layout, spec and ticket fields, statuses, the frontier, escalation tiers, inbox and report shapes. Load at the start of every Pneumo planner or implementer session.
---

# Pneumo Protocol — version 1

Shared reference for every Pneumo agent. Your own steps are in your agent prompt; this file holds what all roles share. Pneumo extends Matt Pocock's skills format: his local-markdown tracker, his spec and ticket templates, his status vocabulary. Templates showing every Pneumo field are in `.pneumo/templates/`, which `pneumo init` copies into the project.

## Roles

| Role | Tool | Writes |
|---|---|---|
| **planner** | Claude Code, Opus | `spec.md`, `issues/`, `GLOSSARY.md`, `docs/adr/` |
| **scout** | Claude Code, Haiku | answers only |
| **implementer** | Claude Code, Sonnet | source inside its ticket's `touches`; that ticket's report |
| **ops** | opencode | `reports/` for floor tickets; `inbox/`; commits only through `pneumo land` |
| **worker**, **worker-strong** | opencode | source inside its ticket's `touches` |
| **the human** | — | approves tickets, answers the inbox, merges |

Every `**Status:**` line is written by a `pneumo` command, so each role changes status by running the command for it.

## Layout

```
GLOSSARY.md, docs/adr/                    domain language and hard-to-reverse decisions
.scratch/<feature>/spec.md                the feature spec
.scratch/<feature>/issues/NN-<slug>.md    one ticket per file
.scratch/<feature>/reports/NN-<slug>.md   one report per ticket; rework adds .r2.md
.scratch/<feature>/inbox/NNN.md           questions waiting on the human
```

Frontmatter and the `**Status:**` / `**Blocked by:**` lines are machine-read: keep their keys and values exactly as in the templates. Everything else is prose.

## Spec

His `/to-spec` sections, plus two after Implementation Decisions:

- **Invariants** — load-bearing constraints. Every ticket inherits them.
- **Free choices** — decisions workers make on their own: naming, internal structure, helper selection, and whatever the spec adds.

Frontmatter: `protocol`, `feature`, `mode` (`normal` | `yolo`), `pressure`, `verification` (proves the whole feature), `verdict` (`pending` | `accepted` | `rework`). Choose `verification` and floor tickets' `verify` from the commands `.pneumo/config.toml` allows the planner and ops to run; approval checks this before changing status. **Amendments** is an append-only section at the end.

## Ticket

A **tracer bullet**: one narrow, complete, verifiable slice. His local ticket template — title, **What to build**, **Blocked by**, **Status**, acceptance criteria — with prose free of paths. Frontmatter adds:

- `route` — `floor` (ops) or `upstairs` (implementer)
- `tier` — `worker` or `worker-strong` (floor only)
- `verify` — the narrow command that proves this ticket
- `touches` — paths and globs this ticket may change
- `budget` — optional, e.g. `{runs: 5}`; the pressure plan sets the default

## Status

`needs-triage` → `ready-for-agent` → `claimed` ⇄ `needs-info` → `resolved` | `wontfix`

| Command | Effect | Run by |
|---|---|---|
| `pneumo approve [NN…]` | `needs-triage` → `ready-for-agent`, commits the plan as `<feature>: plan`, sends HANDOFF | the human (the planner too, in yolo) |
| `pneumo claim <NN>` | → `claimed`, if the ticket is on the frontier | ops, implementer |
| `pneumo ask <NN> <inbox-id>` | → `needs-info` | ops |
| `pneumo land <NN>` | runs `verify`; when green, commits the changes inside `touches` as `<NN>: <title>`, → `resolved`, fills in the report's `commit:`, commits the tracker as `<NN>: report`. Red commits nothing | ops, implementer |
| `pneumo resolve <NN> --commit <sha>` | → `resolved`, once the commit changes files in `touches` and nothing outside them except the feature's `.scratch/` | by hand, for work committed outside `land` |
| `pneumo retriage <NN>` | → `needs-triage`, after an amendment | planner |

## Frontier

The **frontier** is every ticket that is `ready-for-agent`, unblocked, unclaimed, and whose `touches` miss every claimed ticket's. Work only the frontier: `pneumo claim` is the gate, and a refused claim means wait.

## Tiers

Classify every problem:

- **Tier 0 — fix and log.** Typo, lint, local bug, wrong import, fixture. The worker that wrote it fixes it. One line in the report's Tier 0 log.
- **Tier 1 — ask the human.** Ambiguity, two valid implementations, a missing detail, an exhausted budget, a change outside `touches`.
- **Tier 2 — suggest forwarding to the planner.** The spec is wrong: an interface doesn't compose, an invariant can't hold, the plan assumed something false. A broken invariant is always Tier 2.

Anything listed under Free choices is decided on the spot. Tier 1 and Tier 2 both go to the **inbox**.

## Inbox

Floor roles write one question per file, from `templates/inbox.md`: kind, suggested tier, the affected ticket, the options, and a recommendation. Then `pneumo ask`. The human answers (the answer arrives as a message; log it verbatim under the report's Clarifications) or forwards it to the planner. The rest of the frontier keeps moving. An upstairs implementer returns its question to the planner in its final reply instead.

## Report

One per ticket, from `templates/report.md`, shaped so review is cheap:

- **Built** — what now works, in a line or two.
- **Deviations** — anything different from the ticket, with the reason.
- **Invariant attestation** — every invariant, one line each: `upheld` or `violated`.
- **Verify** — pass/fail counts and the failures, trimmed.
- **Clarifications** — inbox answers, verbatim.
- **Tier 0 log** — one line per fix.
- **Open questions and gaps.**

Write the report before `pneumo land`; land fills in its `commit:` with the implementation SHA.

## Silence

Managers talk rarely and in writing. Files carry substance; messages only say a file is ready. Progress is visible in the view, and cost is measured by Pneumo, so reports carry neither.

## Yolo

`mode: yolo` in the spec: the planner may approve, and inbox items go to the planner instead of the human. Permissions stay the same. Each report gains a **Decided without you** section. Not allowed at `pressure: low`.
