# Pneumo

A two-manager coding workflow. Opus plans **upstairs** in Claude Code; an ops manager runs **the floor** in opencode, dispatching cheap worker models; specs go down the tube and reports come back up. Built for deliberate work on one feature at a time in an existing repo.

- [`DESIGN.md`](DESIGN.md) — what Pneumo is and every decision behind it.
- [`PROTOCOL.md`](PROTOCOL.md) — the rulebook the agents follow.
- `templates/` — brief, spec, report, inbox item, worker conventions.
- `plugin/` — the Claude Code plugin: `planner`, `implementer`, `scout`, and the protocol skill.
- `opencode/agents/` — `ops`, `worker`, `worker-strong`.

Status: build step 1 (protocol, templates, agent definitions). The `pneumo` binary comes next.
