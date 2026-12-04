<script lang="ts">
  import { onMount } from "svelte";

  import type {
    ActivityView,
    Dashboard,
    EventView,
    HomeView,
    SessionView,
    TicketDetail,
    TicketView,
  } from "./api/types.ts";

  let dashboard = $state<Dashboard | null>(null);
  let home = $state<HomeView | null>(null);
  let featureName = $state("");
  let copied = $state(false);
  let problem = $state("");
  let busy = $state("");
  let answers = $state<Record<string, string>>({});
  let now = $state(Date.now());
  let selected = $state<number | null>(null);
  let detail = $state<TicketDetail | null>(null);
  let tab = $state<"ticket" | "report" | "diff">("ticket");

  type Lane = {
    ticket: TicketView;
    worker: SessionView | null;
    label: string;
    tone: "idle" | "work" | "done" | "ask" | "wait" | "gate";
  };

  const needsTriage = $derived(
    dashboard?.tickets.filter((t) => t.status === "needs-triage") ?? [],
  );
  const openInbox = $derived(
    dashboard?.inbox.filter((item) => item.status === "open") ?? [],
  );
  const lanes = $derived<Lane[]>(
    dashboard ? dashboard.tickets.map((t) => lane(t, dashboard!.floor.workers)) : [],
  );
  const counts = $derived({
    done: lanes.filter((l) => l.tone === "done").length,
    work: lanes.filter((l) => l.tone === "work").length,
    total: lanes.length,
  });

  function lane(ticket: TicketView, workers: SessionView[]): Lane {
    const worker =
      workers
        .filter((w) => w.ticket === ticket.number)
        .sort((a, b) => (b.doing_at ?? 0) - (a.doing_at ?? 0))[0] ?? null;
    switch (ticket.status) {
      case "needs-triage":
        return { ticket, worker, label: "needs your approval", tone: "gate" };
      case "ready-for-agent":
        return ticket.waiting_on.length
          ? { ticket, worker, label: `waits on ${ticket.waiting_on.map(nn).join(", ")}`, tone: "wait" }
          : { ticket, worker, label: "ready for a worker", tone: "idle" };
      case "claimed":
        if (worker?.state === "busy") return { ticket, worker, label: "working", tone: "work" };
        if (worker) return { ticket, worker, label: "built, landing", tone: "work" };
        return { ticket, worker, label: ticket.route === "upstairs" ? "with the implementer" : "claimed", tone: "work" };
      case "needs-info":
        return { ticket, worker, label: "question in the inbox", tone: "ask" };
      case "resolved":
        return {
          ticket,
          worker,
          label: ticket.commit ? `landed ${ticket.commit.slice(0, 7)}` : "resolved",
          tone: "done",
        };
      default:
        return { ticket, worker, label: ticket.status, tone: "idle" };
    }
  }

  function nn(n: number) {
    return String(n).padStart(2, "0");
  }

  function money(cost: number | null | undefined) {
    if (cost === null || cost === undefined) return "—";
    return `$${cost > 0 && cost < 0.01 ? cost.toFixed(3) : cost.toFixed(2)}`;
  }

  function ago(ms: number | null) {
    if (!ms) return "";
    const s = Math.max(0, Math.round((now - ms) / 1000));
    if (s < 60) return `${s}s ago`;
    if (s < 3600) return `${Math.floor(s / 60)}m ago`;
    return `${Math.floor(s / 3600)}h ago`;
  }

  function clock(ms: number) {
    return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false });
  }

  function shortModel(model: string | null) {
    return (model ?? "unknown").replace(/^opencode-go\//, "").replace(/#default$/, "");
  }

  function windows(usage: Dashboard["usage"]["claude"]) {
    const t = now / 1000;
    return usage.windows.filter((w) => !w.resets_at || w.resets_at > t);
  }

  function resets(seconds: number | null) {
    if (!seconds) return "";
    return `resets ${new Date(seconds * 1000).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" })}`;
  }

  async function refresh() {
    try {
      const response = await fetch("/api/state");
      if (!response.ok) throw new Error(await response.text());
      apply((await response.json()) as EventView);
    } catch (error) {
      problem = String(error);
    }
  }

  async function open(number: number) {
    if (selected === number) {
      selected = null;
      detail = null;
      return;
    }
    selected = number;
    detail = null;
    await loadDetail(number);
  }

  async function loadDetail(number: number) {
    try {
      const response = await fetch(`/api/ticket/${number}`);
      if (!response.ok) throw new Error(await response.text());
      const loaded = (await response.json()) as TicketDetail;
      if (selected === number) {
        detail = loaded;
        if (tab !== "ticket" && !(tab === "report" ? loaded.report : loaded.diff)) tab = "ticket";
      }
    } catch (error) {
      problem = String(error);
    }
  }

  async function act(path: string, body?: unknown) {
    busy = path;
    problem = "";
    try {
      const response = await fetch(path, {
        method: "POST",
        headers: body === undefined ? {} : { "content-type": "application/json" },
        body: body === undefined ? undefined : JSON.stringify(body),
      });
      if (!response.ok) throw new Error(await response.text());
      await refresh();
    } catch (error) {
      problem = String(error);
    } finally {
      busy = "";
    }
  }

  async function copyUp() {
    await navigator.clipboard.writeText("pneumo up");
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  function onEvent(message: MessageEvent) {
    apply(JSON.parse(message.data) as EventView);
  }

  function apply(event: EventView) {
    if (event.kind === "home" && event.home) {
      dashboard = null;
      home = event.home;
      selected = null;
      detail = null;
      problem = "";
    } else if (event.kind === "snapshot" && event.dashboard) {
      home = null;
      const before = dashboard?.tickets.find((t) => t.number === selected);
      dashboard = event.dashboard;
      problem = "";
      const after = dashboard.tickets.find((t) => t.number === selected);
      if (selected !== null && (before?.status !== after?.status || before?.commit !== after?.commit)) {
        void loadDetail(selected);
      }
    } else if (event.kind === "problem" && event.message) {
      problem = event.message;
    }
  }

  function diffClass(line: string) {
    if (line.startsWith("+++") || line.startsWith("---")) return "meta";
    if (line.startsWith("+")) return "add";
    if (line.startsWith("-")) return "del";
    if (line.startsWith("@@") || line.startsWith("diff ")) return "meta";
    return "";
  }

  onMount(() => {
    void refresh();
    const source = new EventSource("/api/events");
    source.onmessage = onEvent;
    source.onerror = () => {
      problem = "live updates disconnected; reconnecting";
    };
    const tick = setInterval(() => (now = Date.now()), 1000);
    return () => {
      source.close();
      clearInterval(tick);
    };
  });
</script>

<svelte:head>
  <title>{dashboard ? `${counts.done}/${counts.total} · ${dashboard.feature}` : "Pneumo"}</title>
</svelte:head>

{#if dashboard}
  <header class="bar">
    <div class="ident">
      <span class="brand">pneumo</span>
      <h1>{dashboard.feature}</h1>
      <span class="chip phase-{dashboard.phase}">{dashboard.phase}</span>
      <span class="muted">{dashboard.pressure} pressure{dashboard.mode === "yolo" ? " · yolo" : ""}</span>
      {#if dashboard.verdict !== "pending"}
        <span class="chip verdict-{dashboard.verdict}">verdict {dashboard.verdict}</span>
      {/if}
    </div>
    <div class="spend">
      <span title="Measured from opencode's token counts at catalog prices">
        floor <strong>{money(dashboard.floor.cost)}</strong>
      </span>
      {#if dashboard.usage.claude.cost !== null}
        <span title="This planner session's estimate, from Claude Code's status line">
          Claude <strong>{money(dashboard.usage.claude.cost)}</strong>
        </span>
      {/if}
      {#each [{ name: "Claude", usage: dashboard.usage.claude }, { name: "Go", usage: dashboard.usage.opencode }] as provider (provider.name)}
        {#each windows(provider.usage) as w (w.label)}
          <span class="window" class:hot={w.used_percentage >= 80 || w.limited} title={resets(w.resets_at)}>
            {provider.name} {w.label}
            <span class="meter"><span style="width: {Math.min(100, w.used_percentage)}%"></span></span>
            {Math.round(w.used_percentage)}%
          </span>
        {/each}
      {/each}
    </div>
  </header>

  {#if problem}
    <p class="problem">{problem}</p>
  {/if}

  {#if needsTriage.length || openInbox.length}
    <section class="attention" aria-label="Needs you">
      {#if needsTriage.length}
        <div class="ask-row">
          <p>
            <strong>{needsTriage.length} ticket{needsTriage.length === 1 ? "" : "s"} need your approval:</strong>
            {needsTriage.map((t) => nn(t.number)).join(", ")}. Approving commits the plan and hands it to ops.
          </p>
          <button class="primary" disabled={busy !== ""} onclick={() => act("/api/approve", { tickets: [] })}>
            Approve {needsTriage.length === 1 ? "it" : "all"}
          </button>
        </div>
      {/if}
      {#each openInbox as item (item.id)}
        <form
          class="ask-row inbox"
          onsubmit={(event) => {
            event.preventDefault();
            void act("/api/answer", { inbox: item.id, text: answers[item.id] ?? "" });
          }}
        >
          <p>
            <strong>Question on {item.ticket}</strong>
            <span class="muted">tier {item.suggested_tier} suggested · inbox {item.id}</span><br />
            {item.question}
          </p>
          <div class="answer">
            <input bind:value={answers[item.id]} placeholder="Answer for ops" aria-label={`Answer inbox ${item.id}`} />
            <button class="primary" disabled={busy !== "" || !answers[item.id]}>Answer</button>
            <button type="button" disabled={busy !== ""} onclick={() => act("/api/forward", { inbox: item.id })}>
              Send to planner
            </button>
          </div>
        </form>
      {/each}
    </section>
  {/if}

  <section class="progress" aria-label="Progress">
    <div class="track">
      {#each lanes as l (l.ticket.number)}
        <span class="seg tone-{l.tone}" title={`${nn(l.ticket.number)} ${l.label}`}></span>
      {/each}
    </div>
    <p>
      <strong>{counts.done}/{counts.total}</strong> landed
      {#if counts.work}· <strong>{counts.work}</strong> in progress{/if}
      {#if dashboard.floor.ops}
        · ops <span class="model">{shortModel(dashboard.floor.ops.model)}</span>
        <span class="state state-{dashboard.floor.ops.state}">{dashboard.floor.ops.state}</span>
        {#if dashboard.floor.ops.doing}
          <code class="doing">{dashboard.floor.ops.doing}</code>
          <span class="muted">{ago(dashboard.floor.ops.doing_at)}</span>
        {/if}
      {:else}
        · <span class="muted">floor {dashboard.floor.status}</span>
      {/if}
      {#if dashboard.floor.off_plan.length}
        · <span class="warn">{dashboard.floor.off_plan.length} session{dashboard.floor.off_plan.length === 1 ? "" : "s"} off plan</span>
      {/if}
      {#if dashboard.phase === "implementing"}
        <button class="link" disabled={busy !== ""} onclick={() => act("/api/resume")}
          title="Start a fresh ops session from the tracker on disk">
          {dashboard.floor.ops ? "restart ops" : "start ops"}
        </button>
      {/if}
    </p>
  </section>

  <div class="grid">
    <section class="lanes" aria-label="Tickets">
      {#if lanes.length === 0}
        <div class="planning">
          <p><strong>Planning upstairs.</strong> Tickets appear here once the planner writes them.</p>
          <p class="muted">
            Start the planner in your Claude Code pane:
            <code>pneumo up</code>
            <button class="link" onclick={copyUp}>{copied ? "copied" : "copy"}</button>
          </p>
        </div>
      {/if}
      {#each lanes as l (l.ticket.number)}
        <button class="lane tone-{l.tone}" class:open={selected === l.ticket.number} onclick={() => open(l.ticket.number)}>
          <span class="num">{nn(l.ticket.number)}</span>
          <span class="body">
            <span class="title">{l.ticket.title.replace(/^\d+:\s*/, "") || l.ticket.slug}</span>
            <span class="sub">
              <span class="status">{l.label}</span>
              {#if l.worker}
                · {l.worker.agent || l.ticket.tier} <span class="model">{shortModel(l.worker.model)}</span>
                · {money(l.worker.cost)}
              {:else}
                · {l.ticket.route === "upstairs" ? "upstairs" : l.ticket.tier}
              {/if}
            </span>
            {#if l.worker?.doing && l.tone === "work"}
              <span class="live">
                <code>{l.worker.doing}</code>
                <span class="muted">{ago(l.worker.doing_at)}</span>
              </span>
            {/if}
          </span>
        </button>
      {/each}
      {#if dashboard.phase === "review"}
        <p class="note">Every ticket is closed. The planner reviews next and records the verdict in the spec.</p>
      {/if}
    </section>

    <aside class="side">
      {#if selected !== null}
        {@const t = dashboard.tickets.find((x) => x.number === selected)}
        <div class="detail">
          <div class="detail-head">
            <h2>{t?.title ?? nn(selected)}</h2>
            <button class="link" onclick={() => open(selected!)} aria-label="Close ticket">close</button>
          </div>
          {#if t}
            <p class="facts">
              <span>verify <code>{t.verify}</code></span>
              <span>touches <code>{t.touches.join("  ")}</code></span>
            </p>
          {/if}
          <div class="tabs" role="tablist">
            <button role="tab" aria-selected={tab === "ticket"} onclick={() => (tab = "ticket")}>Ticket</button>
            <button role="tab" aria-selected={tab === "report"} disabled={!detail?.report} onclick={() => (tab = "report")}>Report</button>
            <button role="tab" aria-selected={tab === "diff"} disabled={!detail?.diff} onclick={() => (tab = "diff")}>Diff</button>
          </div>
          {#if !detail}
            <p class="empty">Loading…</p>
          {:else if tab === "diff" && detail.diff}
            <pre class="doc diff">{#each detail.diff.split("\n") as line, i (i)}<span class={diffClass(line)}>{line}
</span>{/each}</pre>
          {:else if tab === "report" && detail.report}
            <pre class="doc">{detail.report}</pre>
          {:else}
            <pre class="doc">{detail.ticket}</pre>
          {/if}
        </div>
      {:else}
        <h2 class="side-title">Activity</h2>
        <ol class="feed">
          {#each dashboard.activity as a (a.session + a.at + a.text)}
            <li class:failed={a.failed}>
              <time>{clock(a.at)}</time>
              <span class="who" class:ops={a.who === "ops"}>{a.who}</span>
              <span class="what">{a.text}{a.failed ? " — denied or failed" : ""}</span>
            </li>
          {:else}
            <li class="empty">Nothing on the floor yet.</li>
          {/each}
        </ol>
      {/if}
    </aside>
  </div>
{:else if home}
  <main class="home">
    <p class="brand">pneumo</p>
    <h1>No feature in flight</h1>
    <p class="muted"><code>{home.project}</code></p>
    {#if problem}
      <p class="problem">{problem}</p>
    {/if}
    {#if home.ready}
      <form
        class="start"
        onsubmit={(event) => {
          event.preventDefault();
          void act("/api/feature/start", { name: featureName.trim() });
        }}
      >
        <input
          bind:value={featureName}
          placeholder="feature-name"
          aria-label="Feature name"
          pattern="[a-z0-9\-]+"
          title="lowercase letters, digits and dashes"
          autocomplete="off"
        />
        <button class="primary" disabled={busy !== "" || !featureName.trim()}>Start feature</button>
      </form>
      <p class="muted">
        Creates branch <code>pneumo/{featureName.trim() || "<name>"}</code> in its own worktree. Then run
        <code>pneumo up</code> in your Claude Code pane to plan it.
      </p>
    {:else}
      <p>
        This project isn't set up yet. Run <code>pneumo init</code>, fill in <code>.pneumo/config.toml</code>
        and <code>.pneumo/conventions.md</code>, and commit them.
      </p>
    {/if}
  </main>
{:else}
  <p class="loading">{problem || "Reading the tracker…"}</p>
{/if}

<style>
  :global(:root) {
    --bg: #121315;
    --panel: #1a1c1f;
    --line: #2b2e33;
    --text: #e8e6e1;
    --muted: #9a968e;
    --accent: #7aa2ff;
    --work: #7aa2ff;
    --done: #5cc58a;
    --ask: #ff7a66;
    --gate: #e8b04b;
    --wait: #6f6b63;
    --add: #16301f;
    --del: #3a1d1a;
    color-scheme: dark;
  }
  :global(body) {
    margin: 0;
    background: var(--bg);
    color: var(--text);
    font: 14px/1.45 ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  }
  :global(*) {
    box-sizing: border-box;
  }
  code,
  pre,
  .num,
  time,
  .model {
    font-family: ui-monospace, "JetBrains Mono", "SF Mono", Menlo, monospace;
    font-size: 12.5px;
  }
  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
    border: 1px solid var(--line);
    background: var(--panel);
    border-radius: 6px;
    padding: 6px 12px;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: #0d1117;
    font-weight: 600;
  }
  button.link {
    border: 0;
    background: none;
    padding: 0 0 0 6px;
    color: var(--accent);
  }
  .muted {
    color: var(--muted);
  }
  .warn {
    color: var(--ask);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 24px;
    align-items: center;
    justify-content: space-between;
    padding: 10px 20px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    position: sticky;
    top: 0;
    z-index: 2;
  }
  .ident,
  .spend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
  }
  .brand {
    color: var(--muted);
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  h1 {
    margin: 0;
    font-size: 17px;
  }
  .chip {
    border: 1px solid var(--line);
    border-radius: 999px;
    padding: 1px 9px;
    font-size: 12px;
  }
  .phase-implementing {
    color: var(--work);
    border-color: currentColor;
  }
  .phase-review,
  .verdict-accepted {
    color: var(--done);
    border-color: currentColor;
  }
  .verdict-rework {
    color: var(--gate);
    border-color: currentColor;
  }
  .spend {
    color: var(--muted);
    font-size: 13px;
  }
  .spend strong {
    color: var(--text);
  }
  .window {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .meter {
    width: 44px;
    height: 5px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .meter span {
    display: block;
    height: 100%;
    background: var(--muted);
  }
  .window.hot {
    color: var(--ask);
  }
  .window.hot .meter span {
    background: var(--ask);
  }

  .problem {
    margin: 12px 20px 0;
    padding: 8px 12px;
    border-radius: 6px;
    background: var(--del);
    color: var(--ask);
  }

  .attention {
    margin: 14px 20px 0;
    border: 1px solid var(--gate);
    border-radius: 8px;
    background: var(--panel);
  }
  .ask-row {
    display: flex;
    gap: 16px;
    align-items: center;
    justify-content: space-between;
    padding: 12px 14px;
    flex-wrap: wrap;
  }
  .ask-row + .ask-row {
    border-top: 1px solid var(--line);
  }
  .ask-row p {
    margin: 0;
    flex: 1 1 320px;
  }
  .answer {
    display: flex;
    gap: 8px;
    flex: 1 1 420px;
  }
  .answer input {
    flex: 1;
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
  }

  .progress {
    margin: 14px 20px 0;
  }
  .track {
    display: flex;
    gap: 3px;
    height: 8px;
  }
  .seg {
    flex: 1;
    border-radius: 2px;
    background: var(--line);
  }
  .seg.tone-done {
    background: var(--done);
  }
  .seg.tone-work {
    background: var(--work);
  }
  .seg.tone-ask {
    background: var(--ask);
  }
  .seg.tone-gate {
    background: var(--gate);
  }
  .progress p {
    margin: 8px 0 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
  }
  .state-busy {
    color: var(--work);
  }
  .doing {
    max-width: 52ch;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .grid {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(320px, 2fr);
    gap: 16px;
    padding: 14px 20px 24px;
    align-items: start;
  }
  @media (max-width: 900px) {
    .grid {
      grid-template-columns: 1fr;
      padding: 14px 16px 24px;
    }
    .bar,
    .progress,
    .attention,
    .problem {
      margin-left: 16px;
      margin-right: 16px;
    }
    .bar {
      margin: 0;
      padding: 10px 16px;
    }
  }

  .lanes {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lane {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    text-align: left;
    padding: 10px 14px;
    border-radius: 8px;
    border-left: 4px solid var(--line);
  }
  .lane:hover,
  .lane.open {
    border-color: var(--accent);
  }
  .lane.tone-work {
    border-left-color: var(--work);
  }
  .lane.tone-done {
    border-left-color: var(--done);
  }
  .lane.tone-ask {
    border-left-color: var(--ask);
  }
  .lane.tone-gate {
    border-left-color: var(--gate);
  }
  .lane.tone-done .title {
    color: var(--muted);
  }
  .num {
    color: var(--muted);
    font-size: 15px;
    padding-top: 1px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  .sub {
    color: var(--muted);
    font-size: 13px;
  }
  .tone-work .status {
    color: var(--work);
  }
  .tone-done .status {
    color: var(--done);
  }
  .tone-ask .status {
    color: var(--ask);
  }
  .tone-gate .status {
    color: var(--gate);
  }
  .live {
    display: flex;
    gap: 8px;
    align-items: baseline;
    min-width: 0;
  }
  .live code {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .live .muted {
    flex-shrink: 0;
    white-space: nowrap;
  }
  .lane.tone-done {
    padding-top: 6px;
    padding-bottom: 6px;
  }
  .note,
  .empty {
    color: var(--muted);
    margin: 8px 2px;
  }

  .side {
    position: sticky;
    top: 64px;
    max-height: calc(100vh - 80px);
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
  }
  .side-title,
  .detail h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .side-title {
    padding: 10px 14px;
    border-bottom: 1px solid var(--line);
  }
  .feed {
    list-style: none;
    margin: 0;
    padding: 6px 0;
  }
  .feed li {
    display: grid;
    grid-template-columns: auto 34px minmax(0, 1fr);
    gap: 8px;
    padding: 3px 14px;
    font-size: 13px;
  }
  .feed time {
    color: var(--muted);
  }
  .who {
    text-align: center;
    border-radius: 4px;
    font-size: 12px;
    background: var(--bg);
    color: var(--work);
  }
  .who.ops {
    color: var(--muted);
  }
  .what {
    overflow-wrap: anywhere;
  }
  .feed li.failed .what {
    color: var(--ask);
  }

  .detail {
    padding: 12px 14px;
  }
  .detail-head {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--muted);
    margin: 6px 0 10px;
    font-size: 13px;
  }
  .tabs {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 8px;
  }
  .tabs button {
    border: 0;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: none;
    padding: 4px 8px;
  }
  .tabs button[aria-selected="true"] {
    border-bottom-color: var(--accent);
    font-weight: 600;
  }
  .doc {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .diff span {
    display: block;
  }
  .diff .add {
    background: var(--add);
  }
  .diff .del {
    background: var(--del);
  }
  .diff .meta {
    color: var(--muted);
  }
  .loading {
    padding: 40px 20px;
    color: var(--muted);
  }
  .planning {
    border: 1px dashed var(--line);
    border-radius: 8px;
    padding: 14px 16px;
  }
  .planning p {
    margin: 0;
  }
  .planning p + p {
    margin-top: 6px;
  }
  .home {
    max-width: 560px;
    margin: 12vh auto 0;
    padding: 0 16px;
  }
  .home h1 {
    font-size: 22px;
    margin: 4px 0;
  }
  .home .problem {
    margin: 12px 0 0;
  }
  .start {
    display: flex;
    gap: 8px;
    margin: 20px 0 10px;
  }
  .start input {
    flex: 1;
    font: inherit;
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--panel);
    color: var(--text);
  }
</style>
