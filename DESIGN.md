# Pneumo — Design

*A two-manager coding workflow. Named after the pneumatic tubes offices used to shoot written memos between floors: the two managers never talk directly, they send documents, and you can watch each one travel.*

**Status:** design settled (grilling session, 2026-12-03). Build step 1 in progress.
This document records intent and decisions. `PROTOCOL.md` is the operational rulebook the agents follow; where the two disagree, fix one of them.

---

## 1. What Pneumo is

A tool for speeding up deliberate work on **one feature at a time in an existing repo**. Not a vibe-coding tool. You and Opus go hard on understanding, architecting and planning the feature; the volume of implementation goes to cheaper models; you watch the traffic.

Two managers, in two tools, with different jobs:

- **Upstairs — Opus 5.5 in Claude Code (the planner).** You talk to it. It explores, architects, writes the brief and the specs, reviews results. It never edits source.
- **The floor — the ops manager in opencode.** Takes an approved spec, dispatches workers on cheap models, triages what comes back, writes the report. It never edits source either.

Plus a view of the tubes between them, which reads state and never owns it.

Vocabulary, used consistently in the tool: Opus works **upstairs**, ops runs **the floor**, specs go **down the tube**, reports and escalations come **up the tube**, and the floor's spending level is the **pressure**.

## 2. Why

1. **Thinking and typing are different jobs.** The expensive model is worth it for architecture, decomposition and judgement, not for boilerplate across six files. The same applies to reading: Opus explores the codebase through a cheap scout, not by reading files itself.
2. **Two subscriptions that bill separately.** Claude for upstairs, opencode Go for the floor.
3. Parallel implementation is genuinely faster for work that decomposes cleanly.

## 3. Hard constraints

1. **A Claude subscription only authenticates inside Claude Code and its wrappers** (CLI, `claude -p`, Agent SDK, IDE extensions, GitHub Actions). Opus lives in Claude Code.
2. **Claude Code can't host a non-Claude subagent.** The two tools meet only at the process/HTTP boundary.
3. **Subscription limits assume ordinary individual use.** Concurrency is capped by design.
4. **opencode runs one shared background server per user** with an HTTP API. Pneumo talks to it over HTTP.

### Verified facts the design depends on (2026-12-03; Claude Code 2.1.312, opencode 2.4.2)

- Claude Code subagents start with **fresh context**. Only a fork inherits the conversation, and a fork always runs on the parent's model.
- Claude Code permission **deny rules apply to subagents too**, and allow can't override deny. Per-agent write scoping therefore needs a PreToolUse hook, not settings.
- Claude Code subagent `model:` is documented to work but has open reports of being ignored, including specifically for plugin agents. Verify, don't trust.
- opencode 2.4.2 uses the V2 config: `agents`, ordered `permissions` arrays of `{action, resource, effect}`, last match wins, actions such as `edit`, `shell`, `subagent`. A top-level `policies` array can only deny.
- opencode subagents run in the background, in parallel, on their own model, start fresh, are navigable and interruptible in the TUI, and can be sent follow-ups by their parent. Nesting depth defaults to 1. The `subagent` tool has **no worktree option**: children run in the parent's directory.
- A project opencode agent with the same name as a global one is **merged**, not swapped in: scalar fields replace, permission rules append.
- Go meters every paid model against one shared dollar allowance, so token price matters and strong models are scarce. Each response reports its real cost.
- `-contributor` and free Go models train on prompts.

## 4. Roles

| Who | Owns | Never does |
|---|---|---|
| **You** | Intent, taste, priorities, approving specs and amendments, answering the inbox, merging | — |
| **Planner** (Opus, Claude Code) | Briefs, specs, work-item partitioning, amendments, review against intent | Edit source. Narrate worker progress. Set `ready`. |
| **Scout** (Haiku, Claude Code) | Reading the codebase and summarising for the planner | Edit anything |
| **Implementer** (Sonnet, Claude Code) | Specs routed upstairs: work that needs a stronger model than Go has. Writes that spec's report. | Decide anything architectural |
| **Ops** (opencode primary) | Dispatching, ordering, triage, per-item commits, running verification, writing the report | Edit source. Change the file partition. Make architectural decisions. |
| **Workers** (opencode subagents) | One work item each: write code, run its `verify`, iterate | Commit. Touch `plans/`, `reports/`, `.opencode/`, `.claude/`. |

## 5. Units of work

**Feature.** One in flight at a time. Lives on branch `pneumo/<feature>` in its own git worktree, created by `pneumo feature start`. The planner, ops and workers all work in that one directory. Your main checkout is untouched; you merge one branch when the feature is accepted.

**Brief** — `plans/<feature>/brief.md`. Written by the planner with you before any spec: goal, what the code does today in that area, the architecture decision and the rejected alternatives, and the feature-wide invariants. Specs inherit these rather than restating them.

**Spec** — `plans/<feature>/NN-<slug>.md`. Closer to a type signature than a recipe. Routed whole, either to the floor or upstairs; a feature that needs both gets two specs in order (usually upstairs core first, floor fan-out second). A spec contains numbered **work items**, each with a disjoint list of files. Ops may reorder items or run them one at a time, never re-partition files.

**When a spec is worth writing:** at least 2 work items, or one mechanical item expected to run past ~150 lines. Below that: you do it, or the planner hands a Sonnet subagent a plain prompt with no spec and no report, as an acknowledged exception.

**Report** — `reports/<feature>/NN-<slug>.md`. Written by whoever implemented the spec (ops, or the implementer for upstairs specs). Rework writes `NN-<slug>.r2.md`; the original stays.

## 6. Who writes what

One writer per file, enforced by tools, not by asking nicely.

| Path | Writer |
|---|---|
| `plans/` | Planner. Except `status: ready` and `approved_amendments`, which only you set (via `pneumo approve`). |
| `reports/` | Ops (or the implementer, for upstairs specs) |
| Source | Workers / implementer |
| `.opencode/`, `.claude/`, `.pneumo/` | You and `pneumo` only |

- **Shell access counts as edit access.** Managers get an allowlisted shell: read-only commands, `git`, and the project's verification commands.
- **Project overrides may change a model or a prompt, never permissions.** opencode appends project permission rules after global ones, so a project file could loosen a manager. Managers' denies live where a project can't reach them: opencode's deny-only `policies`, and the Claude-side hook.
- **One policy module in the core is the source of truth.** It *is* the Claude-side hook (`pneumo hook pre-tool-use`) and it *generates* opencode's permission rules and `policies` at `pneumo init`, including allow rules for the project's verification commands listed in `.pneumo/config.toml`.
- **Pneumo mode is opt-in per session.** The hook enforces only when the session's agent is `pneumo:planner` (`claude --agent pneumo:planner`, or `pneumo up`). Ordinary `claude` sessions in the same repo are unaffected.

## 7. The floor

- **One ops session per spec.** Created at handoff, closed at verdict. Session ids are machine-local.
- **Each work item has its own narrow `verify` command**, so concurrent workers don't trip over each other's half-written files. Ops runs the spec-level `verification` once all items are done.
- **Ops commits each item** after triage, one commit per item with the item id in the message. Workers never commit.
- **Tier 0 fixes go back to the worker that wrote the code** as a follow-up message. Ops never edits.
- **A fresh worker session per item.** Keeps context short (DeepSeek Flash degrades past ~100K tokens).
- **At most 3 workers at once.**
- **Item budget:** a number of `verify` runs and an allowance share, set by the pressure plan, overridable per item. When a worker exhausts it: ops interrupts it, retries the item **once** in a fresh session on `worker-strong`, and if that fails too, puts it in your inbox as Tier 1 with the last failure attached.
- **Recovery:** if ops dies, the report on disk shows where it was; `pneumo resume` starts a new ops session from it.

## 8. Messages

| # | Message | From → To | Carries |
|---|---|---|---|
| 1 | HANDOFF | You (approve) → Ops | spec path, models per item |
| 2 | CLARIFY | Ops → You | one question, suggested tier, recommendation |
| 3 | ESCALATE | You (forward) → Planner | the inbox item, optionally your note |
| 4 | AMEND | You (approve) → Ops | the amendment number now approved |
| 5 | REPORT | Ops → Planner | report is `reported` |
| 6 | VERDICT | Planner → You | accepted, or rework with reasons |

Principles: managers talk rarely and in writing; **files carry substance, messages are signals.**

- **Approval.** `pneumo approve <spec>` (CLI or UI) sets `ready` and sends HANDOFF to a new ops session. Amendments go through the same command before AMEND goes down.
- **The inbox.** Everything ops needs a human or the planner for lands in one inbox: ops writes an inbox file with a suggested tier and a recommendation, and keeps working on unblocked items. You **answer** it (`pneumo answer`, which sends your reply to ops; ops logs it under the report's Clarifications) or **forward** it to the planner (`pneumo forward`). Ops's tier label is only a suggestion; you're the router.
- **Waking the planner.** After handoff the planner runs `pneumo wait <feature>` in the background. It exits — and so wakes the planner — when the report reaches `reported` or when you forward an inbox item. No daemon; the planner idles at zero cost while the floor works.
- **Review.** The planner re-runs the spec's `verification` itself, reads the attestations as a checklist rather than as evidence, and reads diffs only of the per-item commits for files it flagged as risky.
- **Yolo mode** (`mode: yolo`, per spec): removes the human gates — the planner may approve, and inbox items go straight to the planner — but keeps every permission boundary. The report lists every decision the planner made on your behalf. Refused at `low` pressure.

## 9. Escalation tiers

- **Tier 0 — fix and log.** Typos, lint, a local bug, a wrong import, a fixture. Back to the worker; one line in the report.
- **Tier 1 — ask you.** Ambiguity, two valid implementations, a missing detail, an exhausted budget.
- **Tier 2 — suggest forwarding to the planner.** The spec is wrong: an interface doesn't compose, an invariant can't hold, the plan assumed something false. Violating an invariant is Tier 2 by definition.

The invariants / free-choices split in every spec is what makes tiering mechanical.

## 10. State

Every spec is in exactly one state, derived from files. **The core reads frontmatter only**; bodies are prose for humans and agents, so the protocol's prose can change without touching code.

- **Spec frontmatter:** `status` (`drafting` | `ready` | `accepted` | `rework`), `protocol`, `mode`, `route`, `pressure`, `verification`, `amendments`, `approved_amendments`, and `items` (id, files, route, verify, budget). Files are in frontmatter so `pneumo approve` can check disjointness mechanically.
- **Report frontmatter:** `status` (`dispatched` | `implementing` | `escalated` | `integrating` | `reported`), per-item status and commit.
- **Inbox files:** `reports/<feature>/NN-<slug>.inbox/NNN.md`, with kind, suggested tier, status.
- **Amended** = `amendments > approved_amendments` is pending; once approved, work returns to `implementing`.

```
drafting → ready → dispatched → implementing ⇄ escalated
                                     ↓
                               integrating → reported → accepted
                                                      ↘ rework → ready
```

`PROTOCOL.md` is the single source of the protocol, and `protocol: <n>` is stamped on every spec and report so a version mismatch is visible.

## 11. Models and pressure

Each category is an agent. The **pressure** plan picks the floor's models, reasoning variants and item budgets; the Claude side is fixed.

| Pressure | `ops` | `worker` | `worker-strong` | Item budget |
|---|---|---|---|---|
| **low** | `longcat-2.5` | `deepseek-v4.1-flash` (low) | `longcat-2.5` | 3 runs |
| **normal** (default) | `qwen4-max` | `deepseek-v4.1-flash` (high) | `step-5` | 5 runs |
| **high** | `qwen4-max` (high) | `longcat-2.5` | `qwen4-max` (high) | 7 runs |
| **max** | `qwen4-max` (xhigh) | `step-5` | `qwen4-max` (xhigh) | 10 runs |

All floor models are `opencode-go/<id>`. Claude side: `implementer` = `sonnet`, `scout` = `haiku`.

- Plans live in `~/.config/pneumo/plans.toml` and are editable. A project's committed `.pneumo/config.toml` may **pin** a category; a pin beats the plan.
- Pressure is chosen globally, per project, per feature (`--pressure`) or per spec (`pressure:`); narrowest wins; changes apply to sessions started afterwards.
- The core sets the ops model when it creates the session; the HANDOFF names each item's model; the core reads every worker session afterwards and flags any that ran on a different model (opencode #51071 lets a parent override a child's model unchecked).
- **Refused by policy:** free, `-contributor` and non-`opencode-go/` models; `steps:` on any Go-backed agent (kills the session). Pay-as-you-go is off. `hy4-flash`, `glm-5.4` and `minimax-m4` are in no plan until independent evidence exists. Kimi K3.1 Pro would take `ops` and `worker-strong` in `max` if Go enables it.
- **Cost is measured, not reported.** The core reads real Go costs from opencode's session messages and shows cost per item and per spec. Claude-side cost is approximate (token counts). Cost per *passing* item is the evidence for tuning the plans.
- Agent files keep defaults only, as a fallback when Pneumo isn't in the loop.

## 12. The tool

Rust. A Cargo workspace:

- **`pneumo-core`** — state (frontmatter), policy, the opencode boundary, and the API every front end uses: **commands** (`init`, `feature start`, `up`, `approve`, `answer`, `forward`, `wait`, `resume`, `models`), **queries** (`status(feature)`: spec states, inbox, worker liveness, costs), and one **`subscribe()`** stream merging file changes with opencode's replayable session log. No user I/O.
- **`pneumo-web`** — `axum`; HTTP routes and an SSE stream mapping one-to-one onto the core. No logic.
- **`pneumo`** — the `clap` binary. `pneumo view` starts the web server; every other subcommand calls the core directly.

Rules:
- **Every user action is a core command first.** If it isn't reachable from the CLI, it doesn't exist. A future TUI (`ratatui`) is one more crate.
- **The core is a library, not a daemon.** Nothing breaks because a service isn't running.
- **One boundary module talks to opencode**, over HTTP to the shared server (`reqwest`, auth from `~/.config/opencode/service.json`), hand-writing the ~8 endpoints used. Its tests run against a recorded copy of the installed version's `/openapi.json`, so an API change fails a test.

**The view** is a Svelte 5 SPA. It renders state and calls core commands over HTTP; it never writes files. Types are generated from Rust with `ts-rs` and committed; a test fails if they're stale. Built with Vite + Bun into `web/dist`, embedded with `rust-embed`; a `justfile` builds UI then binary, and `cargo build` fails clearly if `dist` is missing rather than running a JS build. `pneumo view --dev` proxies to Vite. Deleting the view loses nothing but the view.

## 13. Packaging

One repo, one version number, three install targets:

- **The `pneumo` binary.**
- **A Claude Code plugin** — `planner`, `implementer`, `scout`, the protocol as a skill, and the hook.
- **opencode agent definitions** — `ops`, `worker`, `worker-strong` — installed globally.

Committed per project: `plans/`, `reports/`, `.pneumo/config.toml`, a conventions file for workers, generated permission files. Ignored: session ids, event logs, worktrees, forward markers (`.pneumo/local/`).

## 14. Build order

The manual week from the original design is dropped: Pneumo is built directly in ordinary Claude Code sessions and tried on a sandbox. Keeping the core frontmatter-only is what makes protocol churn cheap.

1. `PROTOCOL.md`, the brief/spec/report/inbox/conventions templates, the six agent definitions. *Writing, not code.*
2. Cargo workspace; core state types (frontmatter only); the policy module; `pneumo hook pre-tool-use`.
3. The opencode boundary and every CLI command.
4. **First end-to-end run, CLI only,** in `~/Documents/coding/pneumo-sandbox`: a separate repo, in a language other than Rust, with a fast real test suite and one feature with a genuine invariant. Fix the protocol from what it shows.
5. `subscribe()`, `pneumo view`, the SPA.

## 15. To verify during the build

- `agent_type` is set in hook input for a main session started with `--agent`.
- Whether opencode `policies` can target a single agent.
- Whether opencode resolves `edit` resources project-relative (`reports/*`) or absolute.
- Whether opencode's `{file:...}` prompt include works on 2.4.2 (else the installer copies `PROTOCOL.md` in).
- `scout` and `implementer` actually run on their configured models (plugin `model:` reports). If not, install them as user-level agents.
- `sed -i` and similar aren't classed as read-only by Claude Code's shell rules.
- **You:** "Allow paid endpoints that train on request data" is off in the opencode Go Console (Settings → Privacy).

## 16. Rejected, with reasons

- **Opus inside opencode or another harness.** Needs API credits or violates the terms.
- **Specs that anticipate every branch.** Over-specification is the main failure mode.
- **Opus relaying worker progress.** Turns the costliest model into a progress bar. The view shows progress.
- **Ops reporting more by default.** Less, not more. Anxiety is fixed by a heartbeat in the view.
- **Workers as bare subprocesses with a log file.** Invisible and uninterruptible. opencode's native subagents solve this.
- **A view that holds state.** Then it's infrastructure with a face painted on it.
- **Ops splitting specs into worker tasks.** File partitioning is an architectural call; the planner owns it.
- **Claude-side subagents "inheriting session context".** They don't; only a fork does, and a fork is Opus.
- **A worktree per spec or per worker.** Leaves a pile of branches and splits plans from code. One per feature.
- **A Pneumo daemon.** `wait` in the background and a library core cover it.
- **The core parsing spec bodies.** Every protocol change would become a Rust change.
- **Ops self-reporting cost or test output as evidence.** The core measures cost; the planner re-runs verification.
- **A hand-run manual week before building.** Replaced by building directly and a sandbox run before the view.

## 17. Terms

- **Feature** — one piece of work in flight, on its own branch and worktree.
- **Brief** — the feature's architecture and feature-wide invariants.
- **Spec** — one unit of dispatch, with work items, in `plans/<feature>/`.
- **Work item** — one worker's job: a disjoint set of files and a `verify` command.
- **Report** — what came back, in `reports/<feature>/`.
- **Inbox** — CLARIFY and ESCALATE items waiting on you.
- **Upstairs / the floor** — Claude Code / opencode.
- **Down / up the tube** — handoffs and amendments / reports and escalations.
- **Pressure** — the floor's spending plan.
- **Invariant** — a constraint that can't be broken without escalating.
- **Free choice** — something workers decide without asking.
