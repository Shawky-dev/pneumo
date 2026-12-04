# Pneumo

A two-manager coding workflow. Opus plans **upstairs** in Claude Code; an ops manager runs **the floor** in opencode, dispatching cheap worker models; specs go down the tube and reports come back up. Built for deliberate work on one feature at a time in an existing repo. Its documents extend [Matt Pocock's skills](https://github.com/mattpocock/skills) format: his spec, his tickets, his tracker layout.

- [`DESIGN.md`](DESIGN.md) — what Pneumo is and every decision behind it.
- [`PROTOCOL.md`](PROTOCOL.md) — the rulebook the agents follow.
- `templates/` — spec, ticket, report, inbox item, worker conventions.
- `plugin/` — the Claude Code plugin: `planner`, `implementer`, `scout`, and the protocol skill.
- `opencode/agents/` — `ops`, `worker`, `worker-strong`.

Status: build step 2. `crates/pneumo-core` reads the tracker, computes the frontier, and holds the policy table; `crates/pneumo` provides `pneumo hook pre-tool-use`, the Claude-side guardrail. `cargo test --workspace` also checks that the opencode agents' permissions and the protocol skill match their sources.
