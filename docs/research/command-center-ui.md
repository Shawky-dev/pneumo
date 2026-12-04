# Command-center UI for Pneumo

Date: 2026-12-04

## Summary

The agent products that work well in 2026 converge on one shape: **a conversation is the spine, parallel agents hang off it as cards or a side list grouped by "needs you / working / done", and review happens in a diff pane beside the chat**. Human-in-the-loop moments (approvals, questions, plan review) arrive as **inline cards in the timeline**, and the same items are mirrored into a global "needs attention" signal (a group at the top of the session list, a counter in the tab title, a "next item needing attention" shortcut). Replit's task system is almost exactly Pneumo's model (a main thread plans, proposes tasks you accept or revise, background tasks run in isolated copies on a Drafts / Active / Ready / Done board, you review and apply), so it is the closest reference. For Pneumo, the recommendation is a **chat-first command center**: the planner conversation in the centre, the floor as a live rail of ticket lanes grouped by state, inline cards for approval, inbox questions, permission prompts and the verdict, a diff drawer, and a Ctrl+K palette in which every entry maps to a core command. Embedding the planner is feasible without Node: the Rust core can drive the unmodified `claude` binary through the documented `-p --input-format stream-json --output-format stream-json` protocol, with `--session-id`/`--resume` for continuity and `--permission-prompt-tool` pointed at a `pneumo mcp` tool for approvals. A cheaper first step is a read-only mirror of the terminal planner through the Claude Code plugin's hooks. Two caveats run through all of this: only one process may own a planner session at a time, and Anthropic's terms forbid third-party products from intermediating claude.ai logins. Pneumo stays on the safe side by spawning the user's own unmodified binary and never touching credentials.

Note on sources: several vendors moved their docs during 2026. `cursor.com/docs` now 308-redirects to `docs.grok.com/build` (the Cursor Agents Window is documented as "Grok Build"), `developers.openai.com/codex/*` redirects to `learn.chatgpt.com/docs/*`, and Conductor's docs footer reads "Conductor from Meta". The citations below use the URLs that served the content.

---

## 1. How agent products lay out chat, parallel sessions and review

### Claude Code (CLI agent view, Desktop, web)

- **Agent view** (`claude agents`) is a full-terminal list of background sessions with an input at the bottom. Rows show name, current activity and age, and are grouped so that attention comes first: "Ready for review", "Needs input", "Working", "Completed", plus Pinned. States are Working (animated), Needs input (yellow), Idle (dimmed), Completed (green), Failed (red) and Stopped (grey). The row summary states the blocker directly, e.g. "double jump or wall climb?". **Peek** (`Space`) opens the exact question and lets you reply without attaching; **Attach** (`Enter`/`→`) opens the full session. The terminal title shows "2 awaiting input · claude agents". ([agent view](https://code.claude.com/docs/en/agent-view))
- **Desktop** has a session sidebar, the chat as the main area, and draggable panes for Terminal, Changes (diff), Browser, Files, Plan, Background tasks and subagents. A session details rail carries cards for Environment, **Changes** (`+12 -1`), **Context** (percentage) and Background tasks. A usage ring under the prompt shows plan usage "shared across all your Claude Code surfaces". In the diff you hover a line, click **+** to comment, and submit all comments with Cmd+Enter; Claude then produces a new diff. `/code-review` posts a **Code review card** grouped by file, with "Walk through in changes", "Fix this one" and "Apply fixes". ([desktop](https://code.claude.com/docs/en/desktop))

### OpenAI Codex (ChatGPT desktop app, cloud, app-server)

- The app keeps "several chats visible" across projects; cloud tasks each get their own workspace and are reviewed in the same chat ([app](https://learn.chatgpt.com/docs/app.md), [cloud](https://learn.chatgpt.com/docs/cloud.md)).
- The **review pane** "reflects the state of your Git repository, not just what Codex edited", with scopes **Unstaged / Staged / Commit / Branch / Last turn**. You can "give line-specific feedback, and decide what to stage, revert, commit, or push"; `/review` findings appear "as inline comments in the review pane" ([code review](https://learn.chatgpt.com/docs/code-review.md)).
- The **app-server protocol** is the clearest public model of what such a UI renders. A thread holds turns, and a turn holds typed items: `agentMessage`, `plan`, `reasoning`, `commandExecution` (command, cwd, status, output, exitCode, durationMs), `fileChange` (per-file diffs), `mcpToolCall`, `collabToolCall` (sub-agent threads), `webSearch` and `contextCompaction`. Each item has `item/started` and `item/completed` events plus deltas. The turn also emits `turn/plan/updated` with steps marked `pending | inProgress | completed`, and `turn/diff/updated` with the aggregated unified diff. Thread status carries flags such as `waitingOnApproval` ([app-server](https://learn.chatgpt.com/docs/app-server.md)).

### Cursor Agents Window (now documented as Grok Build)

An "agent-first interface": multi-workspace, a **Diffs view** to "review and commit changes, and manage pull requests", parallel cloud agents, local/cloud handoff, and worktrees per agent ([agents window](https://docs.grok.com/build/agents-window/agent/agents-window.md)). The chat timeline holds **checkpoints**: you click any checkpoint to preview or restore files ([agent overview](https://docs.grok.com/build/agents-window/agent/overview.md)). Plan mode asks clarifying questions, writes an editable markdown plan, and then you "click to build" ([plan mode](https://docs.grok.com/build/agents-window/agent/plan-mode.md)).

### GitHub Copilot coding agent, Agent HQ and mission control

Mission control lets you assign tasks across repos and "watch real-time session logs" that "show reasoning, not just actions", see "status, rationale, and changes" in one place, and steer by pausing, refining or restarting. Review covers session logs, files changed and checks ([mission control blog](https://blog.github.com/ai-and-ml/github-copilot/how-to-orchestrate-agents-using-mission-control/)). The repository **Agents tab** puts a list of agents on the left and the selected session on the right. Similar tool calls are **grouped to reduce noise**, each tool call has its own icon with inline output previews, and file diffs "expand with one click" ([Agents tab changelog](https://blog.github.com/changelog/2026-01-26-introducing-the-agents-tab-in-your-repository/)).

### Devin

A session centres on a worklog/chat. The **Progress tab** brings shell, IDE and browser into "one unified view": click any step to see its commands, edits and browser activity, with command history that lets you jump through time. **Side chats** (`/btw`) are read-only questions that don't interrupt the main session ([session tools](https://docs.devin.ai/work-with-devin/devin-session-tools.md)). For parallel work a coordinator session spins up **managed Devins**, messages them, is woken "when a child finishes or needs input", and monitors each child's ACU consumption ([advanced capabilities](https://docs.devin.ai/work-with-devin/advanced-capabilities.md)).

### Factory

The Factory App is "organized around reviewing and refining whatever a session produces". Diffs and previews render "beside the session that produced them", with inline line-by-line comments on a diff that Droid acts on, and sessions filtered and grouped across projects ([Factory App](https://docs.factory.com/factory-app/overview.md)).

### Replit Agent

This is the closest analogue to Pneumo. The **main thread** is "for direction and decisions", and **background tasks** run in isolated copies. Replit proposes a task list in which each task has a title, description and "View plan", and you choose **Accept tasks** or **Revise plan**. Progress shows in two ways: a **thread view** ("each task runs in its own thread with a live status indicator") and a **board view** with columns **Drafts / Active / Ready / Done**. A finished task shows its work log, test results and preview, and you **Apply** or **Dismiss** it ([task system](https://docs.replit.com/core-concepts/agent/task-system.md)). Worker chats also "appear as a card in your main chat" with an Open button, and a "Main agent" switcher lists the workers reporting to it ([coordinate work](https://docs.replit.com/build/code/coordinate-work.md)).

### Conductor

"Each task gets its own workspace, branch, files, terminal, diff, and review path" ([docs](https://www.conductor.build/docs/)). The workspace is "the unit of delegation" and the branch/PR "the unit of integration" ([workflow](https://www.conductor.build/docs/concepts/workflow)). The **Diff Viewer** has a file list, unified or split views, filtering by commit, and line comments that are sent back to the agent; a **Checks** tab tracks merge readiness ([diff viewer](https://www.conductor.build/docs/reference/diff-viewer)).

### Sculptor (Imbue)

Each agent "runs in its own container". **Pairing Mode** syncs an agent's work into your local repo in both directions, and the tool flags merge conflicts and hands them back to the agent. Every session keeps "plans, chats, tool calls, and code changes" ([Sculptor](https://imbue.com/sculptor/)). The vendor page doesn't document a status list or cost display.

### Vibe Kanban

The Workspaces UI is a **four-panel layout**: a workspace sidebar with status indicators **Running / Idle / Needs Attention** (raised-hand icon), a conversation panel, a context panel (Changes / Logs / Preview), and a details sidebar for git, terminal and notes ([interface](https://vibekanban.com/docs/workspaces/interface.md)). The classic board's task statuses are `Todo, InProgress, InReview, Done, Cancelled` ([source](https://github.com/BloopAI/vibe-kanban/blob/main/crates/db/src/models/task.rs)). Plans arrive as an **approval card in the chat** that you approve or send feedback on, and you can **queue** a message while the agent runs ([chat interface](https://vibekanban.com/docs/workspaces/chat-interface.md)).

### Amp

"The same agent and the same threads everywhere" (web, apps, CLI); the apps notify you when a thread is ready for your next message ([manual](https://ampcode.com/manual)). Amp's public manual page doesn't document thread layout or tool-call rendering, and the `/manual/threads` page returned 404.

### opencode (TUI, web, server)

The v2 server serves its own web UI at `/` ("available by default and password-protected", paired with `opencode pair`) ([web](https://opencode.ai/docs/web/)). The TUI has a command palette (`ctrl+p`) and a `ctrl+x` leader key ([keybinds](https://opencode.ai/docs/keybinds/)). Section 6 covers the API.

### Google Jules

You pick a repo and branch and click "Give me a plan"; Jules presents a plan whose steps you expand and then **approve plan**. "If you leave the page, Jules auto-approves the plan on a timer" ([review plan](https://jules.google/docs/review-plan/)). Progress is a **live activity feed** of steps, outputs, errors and requests for information, with **mini diffs inline in the feed** and a resizable diff editor on the right. At the end a summary lists files, runtime, lines changed, branch and commit message, with Publish branch / Publish PR ([code](https://jules.google/docs/code/)).

### Comparison table

| Product | Primary layout | Progress shown as | Tool calls | Diff / review | Parallel overview | HITL placement |
|---|---|---|---|---|---|---|
| Claude Code agent view | Terminal list + bottom input | Animated icon, one-line activity | — (attach for detail) | — | Grouped by state, attention first | Row shows question; Peek to answer |
| Claude Code Desktop | Sidebar + chat + panes | Chat + rail cards (Changes, Context) | In chat | Diff pane, line comments, review card | Sidebar sessions, split view | Approval cards in chat |
| Codex app | Chats + review pane | Plan steps pending/inProgress/completed | Typed items (command, fileChange…) | Review pane scopes, inline comments | Multiple chats, "next needing attention" | Server-request approvals per item |
| Cursor / Grok Build Agents Window | Agents list + chat + diffs | Chat timeline with checkpoints | In timeline | Diffs view, commit, PR | Parallel local/cloud agents | Plan mode → build |
| Copilot Agents tab | List left, session right | Session log (reasoning first) | Grouped, icons, inline previews | One-click diffs, PR | Repo-level session list | Steer: pause/refine/restart |
| Devin | Worklog + Progress tab | Steps, time-travel through commands | Shell/IDE/browser in one view | PR review (Devin Review) | Coordinator + managed children | Questions in chat; side chats |
| Replit | Main thread + task threads/board | Live status per task; board columns | In task thread | Work log, tests, preview → Apply/Dismiss | Board Drafts/Active/Ready/Done | Accept tasks / Revise plan card |
| Conductor | Workspace list + chat + diff | Per workspace | In chat | Diff viewer comments → agent; Checks | One workspace per task | — (not documented) |
| Vibe Kanban | Four panels | Running/Idle/Needs Attention | Logs panel | Changes panel, inline comments | Sidebar grouped by status; kanban | Approval card in chat |
| Jules | Task + feed + diff editor | Activity feed | In feed | Mini diffs in feed + diff editor | Task list | Plan approval (auto on timer) |

---

## 2. Human-in-the-loop inside a chat timeline

The evidence points one way: **render the request inline where it arises, and also surface it globally.**

- **Inline cards.** Desktop shows approval cards with **Allow once / Allow for this session / Always allow / Deny** ([desktop](https://code.claude.com/docs/en/desktop)). Vibe Kanban shows "an approval card in the chat" with a summary you expand to the full plan ([chat interface](https://vibekanban.com/docs/workspaces/chat-interface.md)). Replit's proposed tasks come with **Accept tasks / Revise plan** ([task system](https://docs.replit.com/core-concepts/agent/task-system.md)). Jules uses an **approve plan** button with a timeout ([review plan](https://jules.google/docs/review-plan/)).
- **Structured questions.** Claude's `AskUserQuestion` tool sends 1–4 questions, each with a `header` (≤12 chars), 2–4 `options` with `label`/`description`, and a `multiSelect` flag. The host answers with `answers` keyed by question text and may offer a free-text "Other" option. A `response` field carries a general reply typed instead of the answers ([user input](https://code.claude.com/docs/en/agent-sdk/user-input)). Agent view answers multiple-choice questions by number key ([agent view](https://code.claude.com/docs/en/agent-view)).
- **Richer approval verbs.** The SDK lets a host approve, approve with modified input, approve and remember (persist a suggested rule), reject with a reason Claude sees, or suggest an alternative ([user input](https://code.claude.com/docs/en/agent-sdk/user-input)). Codex offers `accept`, `acceptForSession`, `decline`, `cancel` and an exec-policy amendment ([app-server](https://learn.chatgpt.com/docs/app-server.md)).
- **Global mirror.** Agent view puts "Needs input" first and counts it in the tab title. Codex has "Next chat needing attention" (⌘⌥A) and "Clear all unread indicators" ([commands](https://learn.chatgpt.com/docs/reference/commands.md)). Codex Micro's Approve/Decline hardware keys act on "the current request" ([Codex Micro](https://learn.chatgpt.com/docs/features/codex-micro.md)).
- **Waiting without blocking.** The SDK callback "can stay pending indefinitely"; for long waits, a `PreToolUse` hook can `defer` so the process exits and resumes later ([user input](https://code.claude.com/docs/en/agent-sdk/user-input)).

For Pneumo, this means the **"needs you" strip should become cards in the timeline**: an approval card for `needs-triage` tickets, a question card per inbox item with Answer and Send to planner, permission or question cards from the planner, and a verdict card. A sticky counter and a "next needing you" key keep them reachable from anywhere.

## 3. Overview of 3–10 parallel workers

- **List grouped by state, attention first**, is the most common pattern: Claude Code agent view ([link](https://code.claude.com/docs/en/agent-view)), the Vibe Kanban accordion layout "grouped by status" ([link](https://vibekanban.com/docs/workspaces/interface.md)), and the Copilot Agents tab list ([link](https://blog.github.com/changelog/2026-01-26-introducing-the-agents-tab-in-your-repository/)).
- **Kanban** columns appear where tasks have a planned lifecycle: Replit's Drafts / Active / Ready / Done ([link](https://docs.replit.com/core-concepts/agent/task-system.md)) and Vibe Kanban's Todo / InProgress / InReview / Done / Cancelled ([source](https://github.com/BloopAI/vibe-kanban/blob/main/crates/db/src/models/task.rs)).
- **Cards in the main chat** link workers to the conversation that spawned them (Replit worker cards with Open, [link](https://docs.replit.com/build/code/coordinate-work.md)).
- **Status vocabulary converges on five colours**: idle/white or dim, working/blue or animated, needs input/amber, done/green, error/red ([Codex Micro](https://learn.chatgpt.com/docs/features/codex-micro.md), [agent view](https://code.claude.com/docs/en/agent-view)).

At 3–10 tickets with dependencies, Pneumo's current one-lane-per-ticket list is right. It should be **grouped** (Needs you / Working / Ready & waiting / Landed) rather than numbered top to bottom, and each lane should keep its live "doing now" line. A five-column kanban would waste width for this count, and a dependency graph adds little once lanes print "waits on 02".

## 4. Cost, usage and limits

- Claude Code Desktop shows context % in a rail card and plan usage in a ring under the prompt ([desktop](https://code.claude.com/docs/en/desktop)). Agent view doesn't show cost, but warns that each session "uses your subscription quota independently" ([agent view](https://code.claude.com/docs/en/agent-view)).
- Headless `result` messages carry `total_cost_usd` and a per-model breakdown; on `--resume` the figure is the whole conversation's total, and "both figures are client-side estimates" ([headless](https://code.claude.com/docs/en/headless)). Sending `/usage` returns a structured `usage_report` whose `rate_limits.limits` rows should be rendered "verbatim" (kind, percent, resets_at, severity). A `rate_limit_event` reports `allowed | allowed_warning | rejected` with `utilization` and `resetsAt` ([TS SDK reference](https://code.claude.com/docs/en/agent-sdk/typescript)). This matters because Pneumo's Claude windows currently come from a status-line wrapper, and the status line doesn't run under `-p`.
- Codex exposes `thread/tokenUsage/updated` ([app-server](https://learn.chatgpt.com/docs/app-server.md)). Devin's coordinator tracks ACU per child ([link](https://docs.devin.ai/work-with-devin/advanced-capabilities.md)). opencode emits `session.usage.updated` (installed 2.4.2 spec, see §6).
- Display rule: use tabular numerals for live numbers ([Vercel guidelines](https://vercel.com/design/guidelines)).

For Pneumo: keep the header meters, add **per-ticket cost on lanes** (already there), **per-turn cost on planner turns** (the delta of `total_cost_usd`, labelled as an estimate), and a **cost per landed ticket** figure in the feature summary, the metric DESIGN §12 names for tuning plans.

## 5. Keyboard and command palette conventions

| Product | Palette | Notable keys |
|---|---|---|
| Codex app | ⌘K or ⌘⇧P "Open command menu" | ⌘N new chat, ⌘1–9 go to chat, ⌘⌥A next needing attention, ⌘/ shortcuts list, ⇧Esc clear unread ([commands](https://learn.chatgpt.com/docs/reference/commands.md)) |
| Grok Build / Cursor | ⌘⇧P | Enter **queues** a message, ⌘Enter force-sends, ⌘⇧⌫ cancels, ⇧Tab rotates modes, ⌘[ / ⌘] switch chats ([shortcuts](https://docs.grok.com/build/agents-window/reference/keyboard-shortcuts.md)) |
| Claude Code agent view | `?` help | ↑/↓, Space peek, Enter attach, Ctrl+X stop, Ctrl+F find, filters `s:blocked` ([agent view](https://code.claude.com/docs/en/agent-view)) |
| Claude Code Desktop | ⌘/ shortcuts | Esc stops Claude, ⌘⇧D diff pane, ⌘; side chat, ⌘⇧M permission mode ([desktop](https://code.claude.com/docs/en/desktop)) |
| Vibe Kanban | ⌘K / Ctrl+K command bar | Command bar lists workspace and git actions ([command bar](https://vibekanban.com/docs/workspaces/command-bar.md)) |
| opencode TUI | ctrl+p | Leader `ctrl+x` ([keybinds](https://opencode.ai/docs/keybinds/)) |

The conventions to adopt are **Ctrl/⌘+K for the palette**, Esc to stop, `?` or Ctrl+/ for help, a "next needing attention" key, number keys to jump between items, Space to peek and Enter to open, and Enter-queues-while-running.

## 6. Embedding the planner conversation

### What Claude Code offers

1. **Headless stream-json.**
   - `claude -p --output-format stream-json --verbose [--include-partial-messages]` emits newline-delimited JSON. The first event is `system/init`, which lists model, tools, MCP servers, plugins and `slash_commands`. After it come `assistant` and `user` messages and `stream_event` (raw API events: `content_block_start/delta/stop`, `text_delta`, `input_json_delta`), `system/api_retry`, and a `result` message with cost and session metadata.
   - `--input-format stream-json` accepts user messages on stdin; `--replay-user-messages` echoes them back.
   - Subagent messages carry `parent_tool_use_id`, and `--forward-subagent-text` includes their text. The planner's `scout` calls would render as nested tool groups.

   Sources: [headless](https://code.claude.com/docs/en/headless), [CLI reference](https://code.claude.com/docs/en/cli-reference), [streaming output](https://code.claude.com/docs/en/agent-sdk/streaming-output).
2. **Session identity.** `--session-id <uuid>` fixes the ID up front, and `--resume <id>` continues it. Flags such as `--settings`, `--plugin-dir` and the tool lists are not restored on resume and must be passed again ([sessions](https://code.claude.com/docs/en/sessions)). Whether `--agent` is restored isn't stated, so pass it every time. **Hard constraint:** "If you resume the same session in two terminals or two `claude -p` runs at the same time, both write to one transcript … messages from one of them can be missing" ([sessions](https://code.claude.com/docs/en/sessions)). The terminal planner and the web planner must never run on one session at the same time. `-p` sessions are also left out of the interactive picker and `--continue`, though `--resume <id>` still opens them.
3. **Slash commands headless.** "User-invoked skills and custom commands work. Include `/skill-name` in the prompt string" ([headless](https://code.claude.com/docs/en/headless)). The SDK docs confirm that sending `/<name>` runs a user-invocable skill, and `system/init.slash_commands` lists what's available ([SDK skills](https://code.claude.com/docs/en/agent-sdk/skills)). `/to-spec` and `/to-tickets` carry `disable-model-invocation: true` (local plugin cache, mattpocock-skills 1.3.1), so only the human can trigger them. That is what the planner wants, and a composer message `/to-spec` satisfies it.
4. **Permissions headless.**
   - `--permission-prompt-tool mcp__<server>__<tool>` routes prompts to an MCP tool. Since v2.1.302, `-p` starts in Manual mode, so unapproved calls are denied unless a `PermissionRequest` hook or the prompt tool approves them.
   - `--permission-prompts none` denies outright, and the denials show up as `permission_denied` messages.

   Sources: [headless](https://code.claude.com/docs/en/headless), [CLI reference](https://code.claude.com/docs/en/cli-reference).

   Pneumo's existing `pneumo hook pre-tool-use` keeps holding the tree regardless of which surface hosts the planner.
5. **Agent SDK (TS/Python).** "A library that runs the Claude Code binary". It adds `canUseTool` (allow with `updatedInput`, deny with `message`, `updatedPermissions` from `suggestions`), `AskUserQuestion` handling, streaming input for follow-ups and interrupts, and typed messages such as `SDKSessionStateChangedMessage` (`running | idle | requires_action`) and `SDKRateLimitEvent`. Sources: [overview](https://code.claude.com/docs/en/agent-sdk/overview), [user input](https://code.claude.com/docs/en/agent-sdk/user-input), [TS reference](https://code.claude.com/docs/en/agent-sdk/typescript). It is TS/Python only, and for other languages the docs say to "run the CLI as a subprocess" ([overview](https://code.claude.com/docs/en/agent-sdk/overview)).
6. **Read-only mirror via hooks.** Hooks receive documented JSON:
   - `UserPromptSubmit` (the prompt) and `PostToolUse` (tool input and response).
   - `Stop` with `last_assistant_message`; use this rather than reading the transcript, which "may lag".
   - `Notification` with `notification_type: permission_prompt | idle_prompt`.

   The transcript JSONL format "is internal to Claude Code and changes between versions" ([hooks](https://code.claude.com/docs/en/hooks), [sessions](https://code.claude.com/docs/en/sessions)), so mirror through hooks rather than parsing transcripts.
7. **Channels** (research preview) push MCP events into a *running interactive* session. A custom channel needs `--dangerously-load-development-channels` during the preview, and replies appear on the other side, not in the terminal ([channels](https://code.claude.com/docs/en/channels)). That is too unstable to build the chat on, though it could later replace `pneumo wait` as the planner's wake-up.
8. **Remote Control** drives a local session from claude.ai, not from a third-party page ([remote control mention](https://code.claude.com/docs/en/channels)), so it doesn't apply here.

### Terms and licensing

- The Agent SDK overview: "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK" ([overview](https://code.claude.com/docs/en/agent-sdk/overview)).
- Legal and compliance page: developers building products "should use API key authentication", may not "route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users", and may not "collect, store, or intermediate Claude.ai credentials or session tokens". It also says: "Nor does it prevent an end user from signing in to the unmodified Claude Code binary with their own Claude subscription". Advertised limits "assume ordinary, individual usage of Claude Code and the Agent SDK" ([legal](https://code.claude.com/docs/en/legal-and-compliance)).
- Reading for Pneumo (not legal advice): spawning the user's own **unmodified** `claude` binary on their machine, under their own login, for their own work, is the same posture as `pneumo up` today. Pneumo should never read, store or proxy credentials. It should pass through `ANTHROPIC_API_KEY` when the user sets one. If Pneumo is distributed to others, the subscription-login path for a web-hosted planner is the grey area worth confirming with Anthropic. The SDK route sits closer to the SDK note's "including agents built on the Claude Agent SDK" than spawning the CLI does.

### opencode server (for the floor)

The installed 2.4.2 server publishes its spec at `/openapi.json`, read here with `opencode api GET /openapi.json`. Pneumo's recorded fixture (`crates/pneumo-core/tests/fixtures/opencode-api-2.4.2.json`) covers only the 12 endpoints Pneumo uses today. The live spec also has the following, which the public spec at [opencode.ai/docs/openapi.json](https://opencode.ai/docs/openapi.json) and the [server docs](https://opencode.ai/docs/server/) match:

- `GET /api/event`: "Subscribe to native events … Volatile by contract: a slow consumer overflows and fails the stream, and events during disconnection are missed". Its 100 `types` include `session.execution.started|succeeded|failed|interrupted`, `session.text.delta`, `session.tool.called|progress|success|failed`, `session.usage.updated`, `permission.asked|replied` and `form.created|replied`.
- `GET /api/session/{id}/message` and `POST /api/session/{id}/prompt`. Prompt "returns once the message is queued"; wait with `POST /api/experimental/session/{id}/wait` or the execution events ([server](https://opencode.ai/docs/server/)).
- `GET /api/session/{id}/diff`: "structured per-file diffs of the files a turn changed".
- `GET /api/permission/request` and `POST /api/session/{id}/permission/{requestID}/reply`. Forms (`/form/{formID}/reply`) are opencode's question mechanism.
- `GET /api/experimental/session/{id}/log?follow=` (already used, durable).

Use `/api/event` for liveness and the durable log or messages for truth. Re-snapshot on reconnect, because the event stream drops events by design.

---

## 7. Visual design: what makes these UIs feel good

- **Attention ordering beats chronology.** Every multi-agent surface sorts "needs you" first ([agent view](https://code.claude.com/docs/en/agent-view), [Vibe Kanban](https://vibekanban.com/docs/workspaces/interface.md), [Codex Micro priority chats](https://learn.chatgpt.com/docs/features/codex-micro.md)).
- **Group tool calls.** Copilot groups "similar tool calls … to reduce noise" with an icon per tool and inline output previews ([Agents tab](https://blog.github.com/changelog/2026-01-26-introducing-the-agents-tab-in-your-repository/)). Codex renders typed items (command with exit code and duration, file change with diff) rather than raw JSON ([app-server](https://learn.chatgpt.com/docs/app-server.md)). Claude's SDK emits a `tool_use_summary` message for this purpose ([TS reference](https://code.claude.com/docs/en/agent-sdk/typescript)).
- **Diffs live next to the work.** Jules puts mini diffs inline in the feed and the full diff in a side editor ([Jules code](https://jules.google/docs/code/)). Desktop has a Changes card with `+12 -1` that opens the diff ([desktop](https://code.claude.com/docs/en/desktop)).
- **Streaming and loading.** Show a loading indicator after a short delay (~150–300 ms) and keep it up for a minimum time (~300–500 ms); processing labels end with "…"; skeletons "mirror final content exactly"; announce changes through polite `aria-live`; set `color-scheme: dark` on `<html>` in dark themes; persist tabs and filters in the URL ([Vercel guidelines](https://vercel.com/design/guidelines)). An animated icon marks "working" in agent view ([link](https://code.claude.com/docs/en/agent-view)).
- **Density with calm chrome.** Linear's redesign aimed to "increase the hierarchy and density of navigation elements", "reduce visual noise, maintain visual alignment", and limit accent colour; it uses LCH for perceptually even themes ([Linear](https://linear.app/now/how-we-redesigned-the-linear-ui)).
- **Empty states teach the next action.** The guidelines call for designing "empty, sparse, dense, & error states" ([Vercel](https://vercel.com/design/guidelines)). Pneumo's "Planning upstairs. Tickets appear here once the planner writes them." is the right kind of copy. It should come with a button.

---

## Recommendations for Pneumo

### Shape: a chat-first command center

```
┌ pneumo ▸ search-filters  implementing · normal · 3/7 landed ───── floor $0.41  Claude ~$2.10 ▕5h 42%▏▕wk 18%▏ Go ▕5h 9%▏ ⌘K ┐
├───────────────────────────────────────────────────────────┬─────────────────────────────────────────────┤
│ PLANNER                                     ● idle         │ FLOOR  ops qwen4-max ● busy  "landing 04"   │
│                                                            │ ── Needs you (2) ─────────────────────────  │
│  you  Let's add saved filters to search.                   │ 05 Parse filter DSL   ⚑ question            │
│  planner  Two questions before I write the spec…           │ 08 Migration          ⚑ needs approval      │
│   ┌ Question · Storage ─────────────────────────────┐      │ ── Working (2) ───────────────────────────  │
│   │ ( ) Per user   ( ) Per workspace   ( ) Other…   │      │ 04 Filter API  worker ds-flash $0.06        │
│   └─────────────────────────────────── [Answer] ────┘      │    ▸ cargo test filter_api  12s             │
│  ▸ scout × 3  read 14 files                    (grouped)  │ 06 UI chips    worker ds-flash $0.04        │
│  planner  Spec written → .scratch/…/spec.md  [open]        │    ▸ edit web/src/Chips.svelte              │
│   ┌ Approve 7 tickets ─────────────────────────────┐      │ ── Ready / waiting (1) ───────────────────  │
│   │ 01 … 07  · 5 floor · 2 upstairs · verify ok    │      │ 07 Docs        waits on 04                  │
│   │ [Approve all] [Review list] [Ask planner…]     │      │ ── Landed (3) ────────────────────────────  │
│   └────────────────────────────────────────────────┘      │ 01 Schema  ✓ a1b2c3d  $0.05   [diff]        │
│   ┌ Floor · 05 asks (tier 1) ──────────────────────┐      │ 02 Store   ✓ 9f8e7d6  $0.07   [diff]        │
│   │ Case-sensitive match? Recommend: no.           │      │ 03 Types   ✓ 77aa01c  $0.03   [diff]        │
│   │ [answer……………] [Answer] [Send to planner]       │      │                                             │
│   └────────────────────────────────────────────────┘      │ ▾ activity (opencode events, newest first)  │
│ ┌────────────────────────────────────────────────────────┐ │ 18:02:11 04 tool bash cargo test ✓ 3.1s    │
│ │ Message the planner…   /to-spec /to-tickets  ⏎ send     │ │ 18:01:58 ops pneumo land 03 ✓              │
│ └────────────────────────────────────────────────────────┘ │                                             │
└───────────────────────────────────────────────────────────┴─────────────────────────────────────────────┘
   Drawer (opens over the right rail on Enter): ticket · report · diff · worker transcript
```

- **Left, about 60%: the planner timeline.** It holds the human and planner messages, tool groups, and the Pneumo **event cards**: Approve, Floor question, Ops restarted, Ticket landed or red, Floor idle, Verdict. Floor events go in the planner timeline because they *are* the conversation's messages in DESIGN §9 (HANDOFF, CLARIFY, ESCALATE, REPORT, VERDICT).
- **Right, about 40%: the floor rail.** Lanes are grouped Needs you / Working / Ready & waiting / Landed (agent view's ordering), with model, cost and a live "doing now" line. An activity feed sits underneath, collapsed by default.
- **Header:** feature, phase, landed count, spend and plan windows. The page title stays `3/7 · feature` and gains a "⚑2" prefix when items need the human (agent view's tab-title count).
- **At narrow widths** the rail becomes a tab ("Floor ⚑2").

### Wiring the planner pane

The planner is built in two steps, and both respect "every user action is a core command first".

**Step A: mirror the terminal planner (read-only, no new risk).** Add hooks to the Pneumo plugin's `hooks.json` (`UserPromptSubmit`, `PostToolUse`, `Stop`, `SubagentStop`, `Notification`). Each one calls a new `pneumo hook planner-event`, which appends one normalized line to `.pneumo/local/planner.jsonl`, and the view tails that file into the timeline.

- `Stop.last_assistant_message` supplies the planner's reply text. `PostToolUse` supplies tool rows. `Notification(permission_prompt)` becomes a card reading "the planner is waiting in your terminal" ([hooks](https://code.claude.com/docs/en/hooks)).
- The composer is disabled, with a hint: "planner is in the terminal pane".
- This matches the user's tmux setup and needs no change to authentication or session ownership.
- Limit: replies arrive per turn, not as tokens.

**Step B: own the planner from the browser (stream-json subprocess from Rust).** Add a `planner` module in `pneumo-core`, a library type `PlannerSession` held by `pneumo view`, with CLI parity:

- `pneumo planner say "<text>"`: one turn, streams to stdout.
- `pneumo planner stop`: interrupts the turn.
- `pneumo planner answer <request-id> …`: answers a permission or question card.

Spawn:

```
claude -p --agent pneumo:planner --session-id <uuid>   (first run; later: --resume <uuid>)
  --input-format stream-json --output-format stream-json --verbose --include-partial-messages
  --replay-user-messages --forward-subagent-text
  --permission-prompt-tool mcp__pneumo__permission --mcp-config <pneumo mcp stdio>
  [--settings <statusline override>]
```

- Store the UUID and the current owner (`terminal` | `view`) in `.pneumo/local/planner.json`. `pneumo up` resumes the same session with `claude --resume <uuid> --agent pneumo:planner`, so the user can switch surfaces. The core refuses to start either surface while the other holds the session, because concurrent writers lose messages ([sessions](https://code.claude.com/docs/en/sessions)).
- The **permission tool** is a small stdio MCP server (`pneumo mcp`). It forwards each request to the view over loopback, renders an inline card (Allow once / Allow for session / Deny with reason), and blocks until answered. `AskUserQuestion` takes the same path and renders as an option card with "Other…". Check that `AskUserQuestion` reaches a `--permission-prompt-tool` the way it reaches `canUseTool` ([user input](https://code.claude.com/docs/en/agent-sdk/user-input)); this is unverified for the CLI path.
- **Interrupt:** send SIGINT, which ends the turn cleanly; SIGTERM leaves the turn unfinished ([headless](https://code.claude.com/docs/en/headless)).
- **Composer autocomplete** comes from `system/init.slash_commands`, so `/to-spec` and `/to-tickets` are one keystroke away. They stay human-typed, as the planner prompt requires.
- **Claude limits** under `-p`: the status-line wrapper doesn't run. Read `rate_limit_event` and send `/usage` once per turn-end, or on a timer, to refresh the windows from `usage_report.rate_limits` ([TS reference](https://code.claude.com/docs/en/agent-sdk/typescript)).
- **The planner's `pneumo wait`** runs as a background command. A `-p` run "waits until the command exits … Claude then takes one more turn" ([headless](https://code.claude.com/docs/en/headless)), so the floor's REPORT wakes the browser planner the same way it wakes the terminal one.

**Why not the Agent SDK?**

| | stream-json subprocess (Rust) | Agent SDK sidecar (TS via Bun/Node) |
|---|---|---|
| Runtime deps | none beyond `claude` | Node or Bun at runtime, a second process to supervise |
| Fits "one boundary module" | yes, one more boundary like `opencode.rs` | adds an IPC hop Rust→TS→claude |
| Approvals | documented MCP `--permission-prompt-tool` | `canUseTool`: richer (`suggestions`, `suppressAlwaysAllowRule`, option previews) |
| Typed messages | hand-written serde types, checked against a recorded fixture like opencode | official TS types |
| Version drift | must track stream-json changes; feature-detect via `system/init.capabilities` | SDK pins a bundled CLI version |
| Terms posture | user's unmodified binary, as today | same binary underneath; the SDK note on claude.ai login applies more directly |

Recommend the **Rust stream-json subprocess**. Keep the SDK as the fallback if MCP-based approvals prove too limited. The SDK's own host protocol to the binary isn't documented for direct use (my inference: the docs describe only the SDK API and the CLI flags), so don't reimplement it.

### Floor workers in the UI

- **Rail lanes** as above, with Pneumo's vocabulary mapped onto the common five colours:

  | Pneumo state | Label | Colour |
  |---|---|---|
  | `needs-triage` | Needs approval | amber |
  | `needs-info` | Question | amber |
  | `claimed` and busy | Working | blue, animated dot |
  | `claimed`, worker idle | Landing | blue |
  | `ready-for-agent`, unblocked | Ready | neutral |
  | waiting on blockers | Waits on 02 | dim |
  | `resolved` | Landed a1b2c3d | green |
  | `wontfix` | Dropped | grey |
  | last verify red | Red | red |

- **Drawer** (Enter on a lane) with tabs: **Ticket**, **Report**, **Diff**, and **Transcript**. The Transcript tab is new: the worker session's messages from `GET /api/session/{id}/message`, rendered with the same tool-call components as the planner pane, so the user can see why ops did something without opening opencode.
- **Liveness.** Subscribe the core to opencode `GET /api/event` with `types=` filtered to session execution, tool, text and usage events, plus `permission.*` and `form.*`. Fold the events into the existing `subscribe()` snapshots, and re-read messages after any reconnect because the stream is volatile ([installed spec / server docs](https://opencode.ai/docs/server/)). Add `/api/event` and `/api/session/{id}/diff` to the recorded fixture first, per DESIGN §13's boundary rule.

### Tool-call rendering (both panes)

- One row per tool call: icon, verb and target (`read src/lib.rs`, `bash cargo test filter_api`, `edit web/src/Chips.svelte +12 −3`), with status and duration on the right. Consecutive reads and greps collapse into "read 14 files" (Copilot's grouping).
- Expanding a row shows the input and trimmed output; edits show a mini diff (Jules). Failed calls use a red left rule.
- Subagent (`scout`, `implementer`) runs nest under their Agent tool row, keyed by `parent_tool_use_id` ([headless](https://code.claude.com/docs/en/headless)).
- Streaming text shows a caret. A "working…" line appears after ~300 ms with no tokens and shows the current tool's name (the SDK docs' `[Using Read...]` pattern, [streaming output](https://code.claude.com/docs/en/agent-sdk/streaming-output)).

### Diff review

- Per ticket: the landed commit's diff, as today, plus a file list, unified or split toggle, and `+n −m` per file (Conductor, Desktop).
- Per feature, in review phase: merge-base…HEAD across all tickets, which the planner's `/code-review` also reads.
- Line comments: each comment becomes a message to the planner, quoting file and line, through a new core command such as `pneumo planner say` with a structured prefix. The view never writes tracker files. Findings become tickets only through the planner and approval, as PROTOCOL.md requires.

### Cost display

- Header: floor $ (measured) and Claude $ (labelled "estimate"), plus provider windows with reset times on hover. A window turns hot at ≥80% or when limited, as it does now.
- Lanes: cost per ticket. Planner turns: the per-turn delta. Feature summary card at verdict: total, cost per landed ticket, and runs used versus budget.
- Use `font-variant-numeric: tabular-nums` throughout ([Vercel](https://vercel.com/design/guidelines)).

### Keyboard

| Key | Action (each maps to a core command or pure navigation) |
|---|---|
| Ctrl/⌘ K | Palette: Approve…, Answer inbox…, Forward…, Retriage…, Restart ops, Start feature…, Open ticket NN, Toggle floor rail |
| `/` or `i` | Focus composer |
| Enter / Shift+Enter | Send / newline. While the planner runs, Enter **queues** and Ctrl+Enter interrupts and sends (Grok Build convention) |
| Esc | Interrupt planner turn (`pneumo planner stop`), or close the drawer |
| `n` | Next item needing you (Codex ⌘⌥A) |
| `j` / `k`, 1–9 | Move between lanes / jump to ticket NN |
| Space / Enter | Peek lane (inline) / open drawer |
| `a` | Approve, on a focused approval card, with a confirm step |
| `d` | Open the diff of the focused ticket |
| `?` | Shortcut sheet |

### Start-feature home screen

The working tree already has `HomeView { project, ready }` and `FeatureRequest { name }` in `web/src/api/types.ts`, and the README says the view "can stay open between features". Build it as:

- A centred card titled **"What are we building?"** with a name field and a **Start feature** button, which calls `pneumo feature start <name>`. Then two choices: **Plan here** (Step B) or **Plan in terminal**, which shows `pneumo up` with a copy button.
- When `ready` is false, the card explains that `pneumo init`'s files must be committed and shows the command.
- Below it, recent features with their verdict, cost and landed/total, read from tracker state.

### Phased build order

1. **Shell and controls.** Two-pane layout, grouped rail, palette, keyboard, home screen, event cards for the existing approve, answer, forward and resume actions, and design tokens. Uses only existing APIs plus `HomeView`.
2. **Planner mirror.** Plugin hooks → `.pneumo/local/planner.jsonl` → timeline; a "waiting in terminal" card. No session ownership changes.
3. **Live floor.** Core subscription to opencode `/api/event`, worker transcript drawer, shared tool-call components, per-turn diffs from `/api/session/{id}/diff`.
4. **Planner in the browser.** `PlannerSession` (stream-json), `pneumo mcp` permission tool, question and permission cards, slash-command autocomplete, interrupt, ownership lock with `pneumo up`, and `/usage`-based Claude windows.
5. **Review.** Feature diff, line comments to the planner, verdict card, and a cost-per-landed-ticket summary.

Each phase ships on its own, and phases 1–3 don't touch Claude authentication or session ownership.

### Open items to verify during the build

- Whether `AskUserQuestion` and plan approval reach `--permission-prompt-tool` in `-p` mode with the same payload as `canUseTool`.
- Whether `--agent` is restored on `--resume` (pass it anyway).
- Whether `/usage` inside a `-p` stream-json session returns `usage_report` under subscription login, given the `user:profile` scope caveat ([TS reference](https://code.claude.com/docs/en/agent-sdk/typescript)).
- The opencode `/api/event` payload shapes for `session.tool.*` in 2.4.2: record them in the fixture before coding against them.
- The terms reading for distributing Pneumo with a browser-hosted planner on subscription login.

---

## Sources

Claude Code / Anthropic
- https://code.claude.com/docs/en/agent-view
- https://code.claude.com/docs/en/desktop
- https://code.claude.com/docs/en/headless
- https://code.claude.com/docs/en/cli-reference
- https://code.claude.com/docs/en/sessions
- https://code.claude.com/docs/en/hooks
- https://code.claude.com/docs/en/channels
- https://code.claude.com/docs/en/legal-and-compliance
- https://code.claude.com/docs/en/agent-sdk/overview
- https://code.claude.com/docs/en/agent-sdk/user-input
- https://code.claude.com/docs/en/agent-sdk/streaming-output
- https://code.claude.com/docs/en/agent-sdk/skills
- https://code.claude.com/docs/en/agent-sdk/typescript

OpenAI Codex
- https://learn.chatgpt.com/docs/app.md
- https://learn.chatgpt.com/docs/cloud.md
- https://learn.chatgpt.com/docs/code-review.md
- https://learn.chatgpt.com/docs/reference/commands.md
- https://learn.chatgpt.com/docs/app-server.md
- https://learn.chatgpt.com/docs/features/codex-micro.md

Cursor (Grok Build)
- https://docs.grok.com/build/agents-window/agent/agents-window.md (redirect target of https://cursor.com/docs/agent/agents-window)
- https://docs.grok.com/build/agents-window/agent/overview.md
- https://docs.grok.com/build/agents-window/agent/plan-mode.md
- https://docs.grok.com/build/agents-window/reference/keyboard-shortcuts.md

GitHub
- https://blog.github.com/ai-and-ml/github-copilot/how-to-orchestrate-agents-using-mission-control/
- https://blog.github.com/changelog/2026-01-26-introducing-the-agents-tab-in-your-repository/

Others
- https://docs.devin.ai/work-with-devin/devin-session-tools.md
- https://docs.devin.ai/work-with-devin/advanced-capabilities.md
- https://docs.factory.com/factory-app/overview.md
- https://docs.replit.com/core-concepts/agent/task-system.md
- https://docs.replit.com/build/code/coordinate-work.md
- https://www.conductor.build/docs/
- https://www.conductor.build/docs/concepts/workflow
- https://www.conductor.build/docs/reference/diff-viewer
- https://imbue.com/sculptor/
- https://vibekanban.com/docs/workspaces/interface.md
- https://vibekanban.com/docs/workspaces/chat-interface.md
- https://vibekanban.com/docs/workspaces/command-bar.md
- https://github.com/BloopAI/vibe-kanban/blob/main/crates/db/src/models/task.rs
- https://ampcode.com/manual
- https://jules.google/docs/review-plan/
- https://jules.google/docs/code/
- https://opencode.ai/docs/server/
- https://opencode.ai/docs/openapi.json
- https://opencode.ai/docs/web/
- https://opencode.ai/docs/keybinds/

Design
- https://vercel.com/design/guidelines
- https://linear.app/now/how-we-redesigned-the-linear-ui

Local
- `opencode api GET /openapi.json` against the installed opencode v2.4.2 server (read-only)
- `crates/pneumo-core/tests/fixtures/opencode-api-2.4.2.json`, `crates/pneumo-core/src/opencode.rs`, `crates/pneumo/src/main.rs` (`pneumo up`), `web/src/App.svelte`, `web/src/api/types.ts`, `DESIGN.md` §9, §12–13, `PROTOCOL.md`, `plugin/agents/planner.md`
- `~/.claude/plugins/cache/claude-plugins-official/mattpocock-skills/1.3.1/skills/engineering/to-spec/SKILL.md` (`disable-model-invocation: true`)

Secondary-only claims: none intentionally. Where vendor pages didn't document something (Amp thread layout, Sculptor status list, Conductor's list layout), the text says so instead of filling in from third-party write-ups.
