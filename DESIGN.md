# Pneumo — Design

*A two-manager coding workflow. Named after the pneumatic tubes offices used to shoot written memos between floors: the two managers never talk directly, they send documents, and you can watch each one travel.*

**Status:** design settled (grilling session, 2026-12-03). Steps 1–5 are built; step 4's first end-to-end sandbox run is accepted.
This document records intent and decisions, for humans. `PROTOCOL.md` is the rulebook the agents follow; where the two disagree, fix one of them.

---

## 1. What Pneumo is

A tool for speeding up deliberate work on **one feature at a time in an existing repo**. Not a vibe-coding tool. You and Opus go hard on understanding, architecting and planning the feature; the volume of implementation goes to cheaper models; you watch the traffic.

- **Upstairs — Opus 5.5 in Claude Code (the planner).** You talk to it. It explores, architects, writes the spec and the tickets, reviews results. It never edits source.
- **The floor — the ops manager in opencode.** Works the frontier of approved tickets, dispatches workers on cheap models, triages what comes back. It never edits source either.
- **The view** of the tubes between them, which reads state and never owns it.

Vocabulary, used consistently in the tool: Opus works **upstairs**, ops runs **the floor**, tickets go **down the tube**, reports and escalations come **up the tube**, and the floor's spending level is the **pressure**.

## 2. Why

1. **Thinking and typing are different jobs.** The expensive model is worth it for architecture, decomposition and judgement, not for boilerplate across six files — nor for reading: it explores through cheaper subagents.
2. **Two subscriptions that bill separately.** Claude upstairs, opencode Go on the floor.
3. Parallel implementation is genuinely faster for work that decomposes cleanly.

## 3. Hard constraints and verified facts

1. **A Claude subscription only authenticates inside Claude Code and its wrappers.** Opus lives in Claude Code.
2. **Claude Code can't host a non-Claude subagent.** The two tools meet only at the process/HTTP boundary.
3. **Subscription limits assume ordinary individual use.** Concurrency is capped by design.
4. **opencode runs one shared background server per user** with an HTTP API. Pneumo talks to it over HTTP.

Verified 2026-12-03 (Claude Code 2.1.312, opencode 2.4.2):

- Claude Code subagents start with **fresh context**. Only a fork inherits the conversation, and a fork always runs on the parent's model.
- Claude Code **deny rules apply to subagents too**, and allow can't override deny. Per-agent write scoping needs a PreToolUse hook.
- Claude Code subagent `model:` has open reports of being ignored, including for plugin agents. Verify, don't trust.
- opencode 2.4.2 uses the V2 config: `agents`, ordered `permissions` arrays of `{action, resource, effect}`, last match wins, `*` matches `/`. Top-level `policies` can only deny, apply to every agent, and cover only `provider`, `tool`, `skill`, `plugin`, `mcp`, `integration` and `websearch` use: no `edit` or `shell`.
- opencode subagents run in the background, in parallel, on their own model, start fresh, are navigable and interruptible in the TUI, and accept follow-ups from their parent. Nesting depth defaults to 1. The `subagent` tool has no worktree option: children run in the parent's directory.
- opencode checks each command in a `&&` or `;` chain against the shell rules: `git status && echo x` is denied when `echo` isn't allowed (verified 2026-12-04).
- A project opencode agent with the same name as a global one is **merged**: scalar fields replace, permission rules append. A project agent file with no body replaces the prompt with an empty one; a permissions-only entry under `agents` in `.opencode/opencode.json` keeps it. Within one project, `opencode.json` rules come before the agent file's.
- The shared server reads a project's config when it first sees the directory (its agents answer 404 for a moment meanwhile) and picks up config edits within a second. It keeps every directory it has loaded; one that's been deleted makes `location.reload` fail for every project until it's evicted.
- A feature worktree nested below its main checkout resolves both project config files, so the generated verify allow appears twice. Pneumo ignores consecutive duplicate rules when checking resolved permissions; repetition is a no-op under last-match-wins (verified in step 4, 2026-12-04).
- Go meters every paid model against one shared dollar allowance, so token price matters. opencode 2.4.2 reports zero cost fields for Go sessions, so Pneumo prices each session's token usage (input, output, reasoning, cache read/write) at the model catalog's rates.
- The catalog lists token prices, not hosting regions. Dispatch can still hit an org region block before the worker starts (step 4).
- opencode resolves `edit`/`write` resources project-relative in a feature worktree: workers wrote source paths and ops wrote tracker paths successfully (step 4).
- The `subagent` tool accepts `model`, and the sandbox's worker sessions ran exactly the model ops passed (step 4).
- The sandbox's opencode skill catalog has no `tdd` skill, so floor workers used the acceptance-criteria-plus-`verify` fallback (step 4).
- `-contributor` and free Go models train on prompts.

## 4. Format foundation: Matt Pocock's skills

Pneumo's documents are an **extension of [mattpocock/skills](https://github.com/mattpocock/skills)**, not a parallel format. Files written by `/to-spec` and `/to-tickets` are valid Pneumo input as they stand, and his skills can read every Pneumo file. Pneumo adds only what his format lacks: routing, models, verify commands, file claims, the floor, the inbox and the view.

- **Layout** is his local-markdown tracker: one folder per feature, `spec.md`, one ticket per file in `issues/`. Plus his domain docs: `GLOSSARY.md` and `docs/adr/`.
- **The planner uses his skills directly**: `grilling` + `domain-modeling` to understand the feature and sharpen the glossary and ADRs, `/to-spec`, `/to-tickets`, and `/code-review` at the end. His `/to-spec` and `/to-tickets` set `disable-model-invocation`, so the planner asks the human to type them at the right moment: the human decides when grilling is done. The planner's prompt provides the tracker (always local markdown in `.scratch/<feature>/`), so nothing is forked and a repo's own tracker setup is untouched. When his skills improve, Pneumo gets it free.
- **Tickets are his tracer bullets**: vertical slices with blocking edges, worked as a **frontier**.
- **His status vocabulary**: `needs-triage`, `ready-for-agent`, `claimed`, `needs-info`, `resolved`, `wontfix`.
- **His lines stay where his skills expect them** (`**Blocked by:**`, `**Status:**`); Pneumo-only fields go in YAML frontmatter, which his skills ignore.
- **Paths stay out of prose**, per his rule; file claims live in frontmatter (`touches:`), machine-read only.
- **Agent-facing docs follow his `writing-for-agents`**: target behaviour stated positively, each rule in one place with pointers to it, his leading words (*frontier*, *claim*, *tracer bullet*, *seam*). Prohibitions appear only as guardrails a tool enforces, paired with the positive target.

## 5. Roles

| Who | Owns |
|---|---|
| **You** | Intent, taste, priorities, approving tickets, answering the inbox, merging |
| **Planner** (Opus, Claude Code) | The spec, the tickets, `GLOSSARY.md` and ADRs, amendments, dispatching upstairs tickets, the verdict |
| **Scout** (Haiku, Claude Code) | Reading the codebase and answering the planner's questions |
| **Implementer** (Sonnet, Claude Code) | Upstairs tickets — work that needs a stronger model than Go has — test-first with `tdd`; its tickets' reports |
| **Ops** (opencode primary) | Working the floor's frontier: claiming, dispatching, triage, per-ticket commits, the floor's reports, the inbox |
| **Workers** (opencode subagents) | One ticket each: code inside its `touches`, `verify` until green |

Managers never edit source. Workers never commit. Both are enforced by tools (§7).

## 6. Units of work

**Feature.** One in flight at a time, on branch `pneumo/<feature>` in its own git worktree (`pneumo feature start`). The planner, ops and workers all work in that one directory. You merge one branch when the feature is accepted.

**Spec** — `.scratch/<feature>/spec.md`. His `/to-spec` template (Problem Statement, Solution, User Stories, Implementation Decisions, Testing Decisions, Out of Scope, Further Notes) plus two Pneumo sections after Implementation Decisions:
- **Invariants** — the load-bearing constraints every ticket inherits. Breaking one is Tier 2 by definition. An invariant that also passes his ADR test (hard to reverse, surprising, a real trade-off) becomes an ADR, and the list points at it.
- **Free choices** — what workers decide without asking.

The spec's frontmatter carries `mode`, `pressure`, the feature-wide `verification` command and the `verdict`. Amendments are appended to its **Amendments** section.

**Ticket** — `.scratch/<feature>/issues/NN-<slug>.md`. His local ticket template (title, **What to build**, **Blocked by**, **Status**, acceptance criteria) plus frontmatter: `route` (`floor` | `upstairs`), `tier` (`worker` | `worker-strong`), `verify` (a narrow command for this ticket), `touches` (paths/globs it may change), optional `budget`.

**When a ticket set is worth writing:** at least 2 tickets, or one mechanical ticket past ~150 lines. Below that: you do it, or the planner hands an implementer a plain prompt, as an acknowledged exception.

**Report** — `.scratch/<feature>/reports/NN-<slug>.md`, one per ticket, written by whoever claimed it. Rework writes `NN-<slug>.r2.md`; the original stays.

**Inbox item** — `.scratch/<feature>/inbox/NNN.md`, written by ops.

`.scratch/` is committed on the feature branch; `pneumo init` warns if the repo gitignores it.

## 7. Who writes what

| Path | Writer |
|---|---|
| `spec.md`, `issues/`, `GLOSSARY.md`, `docs/adr/` | Planner |
| `**Status:**` lines in tickets | `pneumo` commands only (`approve`, `claim`, `resolve`, `ask`, `retriage`) |
| `reports/NN-*.md` | Whoever claimed ticket NN |
| `inbox/` | Ops (`answer`/`forward` status via `pneumo`) |
| Source | Workers and implementers, inside their ticket's `touches` |
| `.opencode/`, `.claude/`, `.pneumo/` | You and `pneumo` only |

- **Shell access counts as edit access.** Managers get an allowlisted shell: read-only commands, `git`, the project's verify commands, and the `pneumo` commands their role uses.
- **Project overrides may change a model or a prompt, never permissions.** opencode can't hold this line itself: a project's `.opencode/` can append rules to any agent, and the last match wins. So before `pneumo` sends the floor anything (handoff, answer, resume), it reads the rules opencode resolves for `ops`, `worker` and `worker-strong` in the project and refuses unless they are exactly the policy module's, plus the verify-command allows for ops. Upstairs, the hook holds the line.
- **One policy module in the core is the source of truth.** It *is* the Claude-side hook (`pneumo hook pre-tool-use`) and it *generates* opencode's permission rules: the global agent files (`pneumo install`) and, at `pneumo init`, allow rules for the verify commands in `.pneumo/config.toml`, written to `.opencode/opencode.json`.
- **Pneumo mode is opt-in per session.** The hook enforces only when the session's agent is `pneumo:planner` (`claude --agent pneumo:planner`, or `pneumo up`).

## 8. The frontier and the floor

- **The frontier** is every ticket that is `ready-for-agent`, unblocked, unclaimed, and whose `touches` don't overlap any claimed ticket's. `pneumo claim` refuses anything else, for either manager. Overlapping tickets simply wait, or the planner orders them with Blocked by.
- **`pneumo resolve` checks the commit against `touches`.** It must change files in `touches` and nothing outside them except the feature's own `.scratch/`, so a report and status lines may ride along. Anything else goes to the inbox as Tier 1.
- **The feature comes from the branch.** Commands act on the feature named by the checked-out `pneumo/<feature>` branch, or `--feature`. Every tracker write takes one lock (`.pneumo/local/tracker.lock`), so two claims can't both win. `.pneumo/local/` is machine-local and git-ignored.
- **Routing is per ticket.** `floor` tickets go to ops; `upstairs` tickets go to implementers the planner dispatches. Both claim through `pneumo`, so the overlap rule covers both sides.
- **One ops session per feature.** HANDOFF the first time, "more tickets ready" after each later approval. Session ids are machine-local. If ops degrades or dies, `pneumo resume` starts a fresh session from the files.
- **A fresh worker session per ticket**, at most 3 at once across the feature. Keeps context short (DeepSeek Flash degrades past ~100K tokens).
- **`pneumo land <NN>` commits each ticket**, run by its claimer (ops for floor tickets, the implementer for upstairs ones) once the report is written. It runs `verify`; green, it commits only the changes inside the ticket's `touches` as `<NN>: <title>`, resolves the ticket, writes that SHA into the report and commits the tracker as `<NN>: report`. Red commits nothing. Mechanics live in Rust, not in model steps: the first sandbox runs spent most of ops's tokens on add/commit/resolve/report-commit, and ops's free `git commit` let it commit source outside every ticket (trial run, 2026-12-04). Ops's shell has no `git add` or `git commit`. `pneumo approve` commits the approved plan; the human commits the final verdict before merging. Workers never commit.
- **Tier 0 fixes go back to the worker that wrote the code** as a follow-up message.
- **Ticket budget:** a number of `verify` runs and an allowance share, from the pressure plan, overridable per ticket. Exhausted: ops interrupts the worker, retries **once** in a fresh session on `worker-strong`, then sends it to the inbox as Tier 1 with the last failure.
- **Test-first:** implementers use his `tdd` skill. Floor workers use it too if opencode can load it (to verify); otherwise the acceptance criteria plus `verify` are the loop.

## 9. Messages

| # | Message | From → To | Carries |
|---|---|---|---|
| 1 | HANDOFF | You (approve) → Ops | feature, the newly ready tickets, model per ticket |
| 2 | CLARIFY | Ops → You | one question, suggested tier, recommendation |
| 3 | ESCALATE | You (forward) → Planner | the inbox item, optionally your note |
| 4 | AMEND | You (approve) → Ops | amended and new tickets now ready |
| 5 | REPORT | Floor → Planner | the frontier is empty: every floor ticket is resolved or waiting on you |
| 6 | VERDICT | Planner → You | accepted, or rework with reasons |

Managers talk rarely and in writing; **files carry substance, messages are signals.**

- **Approval.** `pneumo approve [tickets]` (CLI or UI) first refuses a spec verification the planner can't run or a floor ticket's verification ops can't run under `.pneumo/config.toml`, before changing any status. It then moves `needs-triage` tickets to `ready-for-agent` and sends HANDOFF. The planner tells `/to-tickets` to use `needs-triage`, so nothing reaches the floor without you.
- **The inbox.** Ops writes an inbox item with a suggested tier and a recommendation, calls `pneumo ask` (ticket → `needs-info`), and keeps working the rest of the frontier. You **answer** (`pneumo answer`: your reply goes to ops, which logs it verbatim in the ticket's report) or **forward** (`pneumo forward`: wakes the planner). The tier label is a suggestion; you're the router.
- **Amendments.** The planner appends to the spec's Amendments, edits or adds tickets, and calls `pneumo retriage` on changed ones, which puts them back to `needs-triage` for your approval. An upstairs ticket may be retried while still `claimed` after its implementer stops with a question; claimed floor work stays protected until it resolves or asks.
- **Waking the planner.** After asking for approval the planner runs `pneumo wait` in the background; waiting for any ticket's approval is not floor idle. It exits — waking the planner — when you forward an inbox item, or when no ticket needs approval, floor work has started, and no floor ticket is `ready-for-agent` or `claimed`. No daemon.
- **Approval is yours.** The hook lets the planner run `pneumo approve` only when the spec says `mode: yolo`.
- **Review.** The planner re-runs `verification`, reads the per-ticket reports (attestations as a checklist, not evidence), and runs `/code-review` against the feature's merge-base, so subagents do the diff reading. Findings become new tickets through the normal gate. Then it writes the verdict.
- **Yolo mode** (`mode: yolo` in the spec): the planner may approve, and inbox items go straight to the planner. Every permission boundary stays. Reports list each decision the planner made on your behalf. Refused at `low` pressure.

## 10. Escalation tiers

- **Tier 0 — fix and log.** Typos, lint, a local bug, a wrong import, a fixture. Back to the worker; one line in the report.
- **Tier 1 — ask you.** Ambiguity, two valid implementations, a missing detail, an exhausted budget, a change outside `touches`.
- **Tier 2 — suggest forwarding to the planner.** The spec is wrong: an interface doesn't compose, an invariant can't hold, the plan assumed something false. Breaking an invariant is always Tier 2.

The Invariants / Free choices split is what makes tiering mechanical.

## 11. State

Derived from files; the view reads it and owns none of it. **The core reads only structured fields**: YAML frontmatter, plus the `**Status:**` and `**Blocked by:**` lines of tickets. Every other line is prose for people and agents, so the protocol's prose changes without touching code.

- **Ticket:** `needs-triage` → `ready-for-agent` → `claimed` ⇄ `needs-info` → `resolved` (or `wontfix`); `retriage` sends it back to `needs-triage`.
- **Feature:** *planning* (no tickets) → *implementing* (any ticket open) → *in review* (every ticket resolved or wontfix) → `verdict: accepted` | `rework`.
- `PROTOCOL.md` is the single source of the protocol, and `protocol: <n>` is stamped on spec, tickets and reports so a mismatch is visible.

## 12. Models and pressure

Each category is an agent. The **pressure** plan picks the floor's models, reasoning variants and ticket budgets; the Claude side is fixed (`implementer` = `sonnet`, `scout` = `haiku`).

| Pressure | `ops` | `worker` | `worker-strong` | Budget |
|---|---|---|---|---|
| **low** | `longcat-2.5` | `deepseek-v4.1-flash` (low) | `longcat-2.5` | 3 runs |
| **normal** (default) | `qwen4-max` | `deepseek-v4.1-flash` (high) | `step-5` | 5 runs |
| **high** | `qwen4-max` (high) | `longcat-2.5` | `qwen4-max` (high) | 7 runs |
| **max** | `qwen4-max` (xhigh) | `step-5` | `qwen4-max` (xhigh) | 10 runs |

All floor models are `opencode-go/<id>`.

- The plans above are built in. `~/.config/pneumo/plans.toml` overrides any field (`[high] worker = "opencode-go/step-5"`, `runs = 4`) and the default pressure (`default = "high"`). A project's committed `.pneumo/config.toml` may **pin** a category (`[pins] worker = "…"`); a pin beats the plan. `pneumo models` shows the plan in force and whether opencode can run it.
- Pressure comes from `--pressure`, else the spec's `pressure:`, else `.pneumo/config.toml`, else the plans' default. Changes apply to sessions started afterwards.
- The core sets the ops model at session creation. HANDOFF, "more tickets ready" and RESUME name the worker models and the budget, and ops passes the model as the `subagent` tool's `model` parameter. `pneumo status` flags any session that ran on a model the plan doesn't name for its role (opencode #51071).
- **Refused by policy:** free, `-contributor` and non-`opencode-go/` models; `steps:` on any Go-backed agent. Names are checked when the plan resolves; before any new ops session, opencode's model catalog confirms each model exists, has a price and offers the variant named, and the floor agents are checked for `steps`. Pay-as-you-go is off. `hy4-flash`, `glm-5.4` and `minimax-m4` are in no plan until independent evidence exists. Kimi K3.1 Pro would take `ops` and `worker-strong` in `max` if Go enables it.
- **Cost is measured, not reported.** The core prices each session's token usage from opencode's messages at catalog rates: cost per ticket and per feature. Real invoice reconciliation remains open. Claude-side cost comes from the status-line's session estimate. Cost per *resolved* ticket is the evidence for tuning plans.
- **Limits live beside cost.** The view shows each provider's windows: Claude's 5-hour and weekly percentages from a session-only status-line wrapper, and Go's rolling, weekly and monthly percentages from opencode's local usage endpoint.
- Agent files keep defaults only, as a fallback when Pneumo isn't in the loop.

## 13. The tool

Rust. A Cargo workspace:

- **`pneumo-core`** — state, policy, the opencode boundary, and the API every front end uses: **commands** (`init`, `feature start`, `feature finish`, `up`, `approve`, `claim`, `land`, `resolve`, `ask`, `answer`, `forward`, `retriage`, `wait`, `resume`, `models`), **queries** (`status(feature)`: tickets, frontier, inbox, worker liveness, costs), and one **`subscribe()`** stream of snapshots: tracker state plus each floor session's latest messages (`GET /api/session/{id}/message?limit=`), summarised into a per-session "doing now" line and an activity feed. No user I/O.
- **`pneumo-web`** — `axum`; JSON status, approve/answer/forward/retriage/resume commands, one SSE stream and the built SPA. Routes delegate to the core.
- **`pneumo`** — the `clap` binary. `pneumo view` starts the web server; every other subcommand calls the core directly.

Rules: **every user action is a core command first** (if it isn't reachable from the CLI, it doesn't exist); **the core is a library, not a daemon**; **one boundary module talks to opencode** over HTTP (`ureq`, Basic auth from `$XDG_STATE_HOME/opencode/service.json`, a handful of hand-written endpoints, each checked against a recorded copy of the installed version's API).

**The view** is a Svelte 5 SPA laid out as a command center (`docs/research/command-center-ui.md` records the survey behind it). The left pane holds cards for what needs the human (approval, floor questions to answer or send to the planner, a stalled floor, review and verdict) above the floor's activity feed. The right rail groups ticket lanes by attention (needs you, working, ready and waiting, landed); a ticket opens a drawer with its file, report and landed diff. A command palette (Ctrl/⌘K) and keys (`n`, `j`/`k`, `1`–`9`, `d`, `?`) reach every action. The planner's conversation stays in Claude Code, where the human already reads it; mirroring it into the view was tried and dropped. It renders state and calls core commands over HTTP; it never writes files. The server answers only requests whose `Host` is loopback, so a DNS-rebinding page can't reach its commands. Types generated from Rust with `ts-rs` and committed; a test fails if they're stale. Built with Vite + Bun into `web/dist`, embedded with `rust-embed`; a `justfile` builds UI then binary; `pneumo view --dev` proxies HTTP to Vite, while HMR's websocket connects directly to Vite. `pneumo up` passes a session-only status-line override that records Claude's cost and limits, then passes the same JSON to the user's existing status-line command. A future TUI (`ratatui`) is one more crate.

## 14. Packaging

One repo, one version number, three install targets:

- **The `pneumo` binary.**
- **A Claude Code plugin** — `planner`, `implementer`, `scout`, the protocol skill, the hook (`pneumo hook pre-tool-use` on every tool call). Depends on the mattpocock-skills plugin. The skill's body *is* `PROTOCOL.md`, inlined so agents never need to read a file outside the project; a test keeps the two identical.
- **opencode agents** — `ops`, `worker`, `worker-strong` — installed globally, with `PROTOCOL.md` copied to `~/.config/opencode/pneumo/`.

`pneumo install` writes the opencode agents and `PROTOCOL.md` (compiled into the binary) and installs the plugin from this repo's marketplace (`.claude-plugin/marketplace.json`; `--plugin-from` takes a local checkout). It refuses to replace an opencode agent of the same name that isn't Pneumo's.

`pneumo init` is safe to re-run: it keeps the project's own templates, conventions and config, and re-syncs the verify allows. `pneumo feature start <name>` puts the worktree at `.pneumo/local/worktrees/<name>` in the main checkout, and refuses while another feature is in flight, before `init`'s files are committed (the worktree checks out HEAD), or while `.pneumo/conventions.md` still has the template's `<...>` blanks, since every worker reads it. `pneumo feature finish` ends a feature once its verdict is accepted, its tracker committed and its branch merged: it unloads the worktree from opencode (a deleted directory the server still holds breaks config reload for every project), then removes the worktree and the branch. `pneumo up` starts the planner there. Every feature command acts in that worktree, whether it runs there or in the main checkout, so the human never changes directory. `pneumo view` serves the project rather than one feature: with nothing in flight it shows a start screen that runs `feature start`, and it follows whichever feature is in flight without a restart.

Committed per project: `.pneumo/templates/` (copied by `pneumo init`), `.scratch/<feature>/` on feature branches, `GLOSSARY.md`, `docs/adr/`, `.pneumo/config.toml`, the workers' conventions file, generated permission files. Ignored: `.pneumo/local/` (session ids, event logs, forward markers) and worktrees.

## 15. Build order

Pneumo is built directly in ordinary Claude Code sessions and tried on a sandbox; no hand-run pilot. Reading only structured fields is what keeps protocol churn cheap.

1. `PROTOCOL.md`, the templates, the six agent definitions. *Writing, not code.*
2. Cargo workspace; core state types; the policy module; `pneumo hook pre-tool-use`.
3. The opencode boundary and every CLI command.
4. **First end-to-end run, CLI only,** in `~/Documents/coding/pneumo-sandbox`: a separate repo in a language other than Rust, with a fast test suite and one feature with a genuine invariant. Fix the protocol from what it shows.
5. `subscribe()`, `pneumo view`, the SPA.

## 16. To verify during the build

Verified in step 2 (Claude Code 2.1.312): a session started with `--agent pneumo:planner` reports `agent_type: "pneumo:planner"` and no `agent_id`; its subagents report their own `agent_type` and `agent_id` and share its `session_id`. The hook registers planner sessions in `.pneumo/local/sessions/` and holds any other agent in them to read-only (**guest**) rules. A hook deny holds even under `acceptEdits`.

Still open:

- `scout` and `implementer` actually run on their configured models; the first sandbox routed every ticket to the floor.
- `worker-strong` in a real budget-exhaustion retry; the first sandbox needed no retry.
- Real Go spend reconciliation. opencode returns zero cost fields, so Pneumo computes spend from tokens and catalog prices; it has not been checked against the provider invoice.
- Region preflight. The model catalog exposes prices but no hosting-region metadata, so preflight cannot catch a region block before dispatch.
- Dev HMR through `pneumo view --dev`; the HTTP proxy works, and Vite's websocket remains a direct connection to port 5173.
- Usage freshness. Claude limits update only from an active planner's status line, Claude cost is that session's estimate, and the opencode usage route is undocumented and percentage-only.
- `sed -i` and similar aren't classed as read-only by Claude Code's shell rules.
- **You:** "Allow paid endpoints that train on request data" is off in the opencode Go Console.

## 17. Rejected, with reasons

- **Opus inside opencode or another harness.** Needs API credits or violates the terms.
- **Specs that anticipate every branch.** Over-specification is the main failure mode.
- **Opus relaying worker progress.** Turns the costliest model into a progress bar. The view shows progress.
- **Ops reporting more by default.** Less, not more. A heartbeat in the view fixes anxiety.
- **Workers as bare subprocesses with a log file.** opencode's native subagents are visible and interruptible.
- **A view that holds state.** Then it's infrastructure with a face painted on it.
- **A Pneumo-only document format.** Pneumo extends Matt Pocock's; his skills and Pneumo read the same files.
- **A spec layer between the feature spec and tickets.** His spec + tickets cover it with one layer fewer.
- **Disjoint file partitions per work item.** Vertical slices share files; `touches` + the frontier rule handle overlap mechanically.
- **Ops splitting work into tasks.** Ticket boundaries are architectural; the planner owns them.
- **Claude-side subagents "inheriting session context".** Only a fork does, and a fork is Opus.
- **A worktree per ticket or per worker.** Leaves a pile of branches and splits the tracker from the code. One per feature.
- **A Pneumo daemon.** `wait` in the background and a library core cover it.
- **The core parsing prose.** Every protocol change would become a Rust change.
- **Ops self-reporting cost or test output as evidence.** The core measures cost; the planner re-runs verification.
- **A hand-run pilot week.** Replaced by building directly and a sandbox run before the view.

## 18. Terms

- **Feature** — one piece of work in flight, on its own branch and worktree.
- **Spec** — the feature's `spec.md`: his sections plus Invariants and Free choices.
- **Ticket** — one tracer-bullet slice in `issues/`; one worker or implementer each.
- **Frontier** — the tickets that can be claimed right now.
- **Claim** — taking a ticket, through `pneumo claim`; refused on overlap.
- **Touches** — the paths a ticket may change.
- **Report** — what came back for one ticket.
- **Inbox** — CLARIFY and ESCALATE items waiting on you.
- **Upstairs / the floor** — Claude Code / opencode.
- **Down / up the tube** — handoffs and amendments / reports and escalations.
- **Pressure** — the floor's spending plan.
- **Invariant** — a constraint that can't be broken without escalating.
- **Free choice** — something workers decide without asking.
