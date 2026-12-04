# Pneumo

A two-manager coding workflow. Opus plans **upstairs** in Claude Code; an ops manager runs **the floor** in opencode, dispatching cheap worker models; specs go down the tube and reports come back up. Built for deliberate work on one feature at a time in an existing repo. Its documents extend [Matt Pocock's skills](https://github.com/mattpocock/skills) format: his spec, his tickets, his tracker layout.

- [`DESIGN.md`](DESIGN.md) — what Pneumo is and every decision behind it.
- [`PROTOCOL.md`](PROTOCOL.md) — the rulebook the agents follow.
- `templates/` — spec, ticket, report, inbox item, worker conventions.
- `plugin/` — the Claude Code plugin: `planner`, `implementer`, `scout`, and the protocol skill.
- `opencode/agents/` — `ops`, `worker`, `worker-strong`.
- `web/` — the Svelte 5 view, built with Vite and embedded in `pneumo view`.

Status: steps 1–5 are built. The CLI covers planning handoff, the floor's frontier, inbox routing, pressure plans and status; `pneumo view` shows the same state live, both providers' spend and plan windows, and accepts approvals, inbox answers and routing actions.

Build the UI and binary with `just build`. Run the view from your project. It can stay open between features: with none in flight it offers to start one, and every feature command finds the feature in flight:

```sh
pneumo view
```

For Vite hot reload, run `bun run dev` in `web/`, then `pneumo view --dev`.
