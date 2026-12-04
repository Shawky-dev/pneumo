<script lang="ts">
  import { onMount } from "svelte";

  import type {
    Dashboard,
    EventView,
    LogView,
  } from "./api/types.ts";

  let dashboard = $state<Dashboard | null>(null);
  let logs = $state<LogView[]>([]);
  let problem = $state("");
  let busy = $state("");
  let answers = $state<Record<string, string>>({});

  const needsTriage = $derived(
    dashboard?.tickets.filter((ticket) => ticket.status === "needs-triage") ??
      [],
  );
  const openInbox = $derived(
    dashboard?.inbox.filter((item) => item.status === "open") ?? [],
  );
  const providers = $derived(
    dashboard
      ? [
          { name: "Claude", usage: dashboard.usage.claude },
          { name: "opencode", usage: dashboard.usage.opencode },
        ]
      : [],
  );

  function liveWindows(windows: Dashboard["usage"]["claude"]["windows"]) {
    const now = Date.now() / 1000;
    return windows.filter((window) => !window.resets_at || window.resets_at > now);
  }

  function resetLabel(seconds: number | null) {
    if (!seconds) return "";
    return new Date(seconds * 1000).toLocaleString([], {
      weekday: "short",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function money(cost: number | null) {
    if (cost === null) return "cost unavailable";
    return `$${cost > 0 && cost < 0.01 ? cost.toFixed(4) : cost.toFixed(2)}`;
  }

  async function refresh() {
    try {
      const response = await fetch("/api/status");
      if (!response.ok) throw new Error(await response.text());
      dashboard = (await response.json()) as Dashboard;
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

  function onEvent(message: MessageEvent) {
    const event = JSON.parse(message.data) as EventView;
    if (event.kind === "snapshot" && event.dashboard) {
      dashboard = event.dashboard;
      problem = "";
    } else if (event.kind === "log" && event.log) {
      logs = [event.log, ...logs].slice(0, 80);
    } else if (event.kind === "problem" && event.message) {
      problem = event.message;
    }
  }

  onMount(() => {
    void refresh();
    const source = new EventSource("/api/events");
    source.onmessage = onEvent;
    source.onerror = () => {
      problem = "live updates disconnected; reconnecting";
    };
    return () => source.close();
  });
</script>

<svelte:head>
  <title>Pneumo — {dashboard?.feature ?? "view"}</title>
</svelte:head>

<main>
  <header class="masthead">
    <div>
      <p class="eyebrow">PNEUMO · THE TUBES</p>
      <h1>{dashboard?.feature ?? "Waiting for the floor"}</h1>
    </div>
    {#if dashboard}
      <div class="vitals">
        <span class="pill phase-{dashboard.phase}">{dashboard.phase}</span>
        <span>{dashboard.pressure} pressure</span>
        <span>mode {dashboard.mode}</span>
        <span class="verdict verdict-{dashboard.verdict}">
          {dashboard.verdict}
        </span>
      </div>
    {/if}
  </header>

  {#if problem}
    <p class="problem">{problem}</p>
  {/if}

  {#if dashboard}
    <section class="summary">
      <div>
        <strong>{dashboard.tickets.length}</strong>
        <span>tickets</span>
      </div>
      <div>
        <strong>{dashboard.frontier.length}</strong>
        <span>on the frontier</span>
      </div>
      <div>
        <strong>{openInbox.length}</strong>
        <span>open inbox</span>
      </div>
      <div>
        <strong>{money(dashboard.floor.cost)}</strong>
        <span>floor cost</span>
      </div>
      <div class="floor-state">
        <strong>{dashboard.floor.status}</strong>
        <span>
          {dashboard.floor.workers.length} worker sessions
          {#if dashboard.floor.detail}
            · {dashboard.floor.detail}
          {/if}
        </span>
      </div>
    </section>

    <section class="usage">
      {#each providers as provider (provider.name)}
        <article class="provider">
          <header>
            <h2>{provider.name}</h2>
            <strong>{money(provider.usage.cost)}</strong>
          </header>
          {#each liveWindows(provider.usage.windows) as window (window.label)}
            <div class="meter" class:limited={window.limited}>
              <span>{window.label}</span>
              <div class="track">
                <div
                  class="fill"
                  class:hot={window.used_percentage >= 80}
                  style={`width: ${Math.min(100, window.used_percentage)}%`}
                ></div>
              </div>
              <strong>{Math.round(window.used_percentage)}%</strong>
              <small>{resetLabel(window.resets_at)}</small>
            </div>
          {:else}
            <p class="empty">{provider.usage.detail || "No limit window reported."}</p>
          {/each}
        </article>
      {/each}
    </section>

    <div class="columns">
      <section class="panel tickets">
        <div class="panel-heading">
          <h2>Tickets</h2>
          {#if needsTriage.length > 0}
            <button
              onclick={() => act("/api/approve", { tickets: [] })}
              disabled={busy !== ""}
            >
              {busy === "/api/approve" ? "Approving…" : `Approve ${needsTriage.length}`}
            </button>
          {/if}
        </div>
        <ol>
          {#each dashboard.tickets as ticket (ticket.number)}
            <li class="ticket status-{ticket.status}">
              <div class="ticket-number">{String(ticket.number).padStart(2, "0")}</div>
              <div class="ticket-copy">
                <a href={`/api/status`} onclick={(event) => event.preventDefault()}>
                  {ticket.title || ticket.slug}
                </a>
                <p>
                  {ticket.route} / {ticket.tier}
                  {#if ticket.blocked_by.length}
                    · blocked by {ticket.blocked_by.join(", ")}
                  {/if}
                </p>
              </div>
              <span class="status">{ticket.status}</span>
            </li>
          {:else}
            <li class="empty">The planner has not written tickets yet.</li>
          {/each}
        </ol>
        {#if dashboard.frontier.length}
          <p class="frontier">
            Frontier: {dashboard.frontier
              .map((number) => String(number).padStart(2, "0"))
              .join(", ")}
          </p>
        {/if}
      </section>

      <section class="panel inbox">
        <div class="panel-heading">
          <h2>Inbox</h2>
          {#if dashboard.floor.status !== "live"}
            <button
              class="quiet"
              onclick={() => act("/api/resume")}
              disabled={busy !== ""}
            >
              Start ops
            </button>
          {/if}
        </div>
        {#each dashboard.inbox as item (item.id)}
          <article class="inbox-item inbox-{item.status}">
            <header>
              <span class="inbox-id">{item.id}</span>
              <strong>{item.question}</strong>
            </header>
            <p>
              ticket {item.ticket} · {item.kind} · suggested tier
              {item.suggested_tier} · {item.status}
            </p>
            {#if item.status === "open"}
              <form
                onsubmit={(event) => {
                  event.preventDefault();
                  void act("/api/answer", {
                    inbox: item.id,
                    text: answers[item.id] ?? "",
                  });
                }}
              >
                <input
                  bind:value={answers[item.id]}
                  placeholder="Answer for ops"
                  aria-label={`Answer inbox ${item.id}`}
                />
                <button disabled={busy !== ""}>Send</button>
                <button
                  type="button"
                  class="quiet"
                  disabled={busy !== ""}
                  onclick={() => act("/api/forward", { inbox: item.id })}
                >
                  Forward
                </button>
              </form>
            {/if}
          </article>
        {:else}
          <p class="empty">Nothing waiting on you.</p>
        {/each}
      </section>

      <section class="panel floor">
        <div class="panel-heading">
          <h2>The floor</h2>
          <span class="muted">{dashboard.floor.off_plan.length} off plan</span>
        </div>
        {#if dashboard.floor.ops}
          <article class="session">
            <span class="agent">ops</span>
            <strong>{dashboard.floor.ops.model ?? "unknown model"}</strong>
            <span>{dashboard.floor.ops.state}</span>
          </article>
        {/if}
        {#each dashboard.floor.workers as worker (worker.id)}
          <article class="session">
            <span class="agent">{worker.agent || "worker"}</span>
            <strong>{worker.model ?? "unknown model"}</strong>
            <span>{worker.state}</span>
            <small>{worker.title}</small>
          </article>
        {:else}
          <p class="empty">No worker sessions yet.</p>
        {/each}
      </section>

      <section class="panel logs">
        <div class="panel-heading">
          <h2>Live log</h2>
          <span class="muted">{logs.length} events</span>
        </div>
        <ol>
          {#each logs as log (log.session + String(log.seq) + log.kind)}
            <li>
              <span class="log-kind">{log.kind}</span>
              <code>{log.data}</code>
            </li>
          {:else}
            <li class="empty">
              Waiting for durable session events. Status snapshots still update.
            </li>
          {/each}
        </ol>
      </section>
    </div>
  {:else}
    <p class="loading">Reading the tracker…</p>
  {/if}
</main>

<style>
  :global(:root) {
    color-scheme: dark;
    font-family: ui-sans-serif, system-ui, sans-serif;
    background: #101214;
    color: #e7e3da;
  }

  :global(*) {
    box-sizing: border-box;
  }

  :global(body) {
    margin: 0;
    min-width: 320px;
    background:
      radial-gradient(circle at 15% -10%, #24303a 0, transparent 36rem),
      #101214;
  }

  main {
    width: min(1440px, 100%);
    margin: 0 auto;
    padding: 2rem;
  }

  .masthead {
    display: flex;
    align-items: end;
    justify-content: space-between;
    gap: 2rem;
    border-bottom: 1px solid #343b40;
    padding-bottom: 1.25rem;
    margin-bottom: 1.25rem;
  }

  .eyebrow {
    margin: 0 0 0.4rem;
    color: #d7a75d;
    font: 600 0.7rem/1 ui-monospace, monospace;
    letter-spacing: 0.18em;
  }

  h1 {
    margin: 0;
    font-size: clamp(2rem, 5vw, 4rem);
    letter-spacing: -0.04em;
    line-height: 0.95;
  }

  .vitals {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: end;
    gap: 0.6rem;
    color: #9aa3a8;
    font-size: 0.8rem;
  }

  .pill,
  .verdict,
  .status {
    border: 1px solid #3e484e;
    border-radius: 999px;
    padding: 0.2rem 0.55rem;
    font: 600 0.7rem/1.4 ui-monospace, monospace;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .phase-review,
  .verdict-accepted,
  .status-resolved {
    border-color: #3f7a57;
    color: #8ed2a5;
  }

  .phase-implementing,
  .status-claimed {
    border-color: #7c6739;
    color: #e0bd77;
  }

  .verdict-rework,
  .status-needs-info {
    border-color: #8e4b4b;
    color: #ee9292;
  }

  .problem {
    border: 1px solid #7d3e3e;
    background: #2a1717;
    color: #ffb4b4;
    padding: 0.75rem 1rem;
    border-radius: 0.4rem;
  }

  .summary {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 1px;
    background: #343b40;
    border: 1px solid #343b40;
    margin-bottom: 1.25rem;
  }

  .summary > div {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    background: #15191c;
    padding: 0.8rem 1rem;
    min-width: 0;
  }

  .summary strong {
    font: 600 1.25rem/1.2 ui-monospace, monospace;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .summary span {
    color: #858f95;
    font-size: 0.75rem;
  }

  .usage {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 1rem;
    margin-bottom: 1rem;
  }

  .provider {
    border: 1px solid #343b40;
    background: #15191c;
    padding: 0.8rem 1rem;
  }

  .provider > header {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 1rem;
    margin-bottom: 0.55rem;
  }

  .provider > header strong {
    color: #d7a75d;
    font: 600 0.9rem/1 ui-monospace, monospace;
  }

  .meter {
    display: grid;
    grid-template-columns: 3.8rem minmax(0, 1fr) 2.5rem auto;
    gap: 0.55rem;
    align-items: center;
    padding: 0.22rem 0;
    color: #9aa3a8;
    font-size: 0.72rem;
  }

  .meter > strong {
    color: #e7e3da;
    text-align: right;
    font: 600 0.72rem/1 ui-monospace, monospace;
  }

  .meter > small {
    min-width: 7.5rem;
    text-align: right;
    color: #69757c;
  }

  .track {
    height: 0.38rem;
    overflow: hidden;
    background: #262d31;
    border-radius: 999px;
  }

  .fill {
    height: 100%;
    background: #d7a75d;
  }

  .fill.hot,
  .limited .fill {
    background: #e06c6c;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
    gap: 1rem;
    align-items: start;
  }

  .panel {
    border: 1px solid #343b40;
    background: #15191c;
    min-width: 0;
  }

  .panel-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    border-bottom: 1px solid #2d3439;
    padding: 0.8rem 1rem;
  }

  h2 {
    margin: 0;
    font-size: 0.8rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #b8c0c4;
  }

  button {
    border: 1px solid #c09553;
    border-radius: 0.3rem;
    background: #d7a75d;
    color: #17120b;
    padding: 0.35rem 0.7rem;
    font: 600 0.75rem/1.2 ui-monospace, monospace;
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.5;
    cursor: wait;
  }

  button.quiet {
    background: transparent;
    color: #cfd5d7;
    border-color: #3e484e;
  }

  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ticket {
    display: grid;
    grid-template-columns: 3rem minmax(0, 1fr) auto;
    gap: 1rem;
    align-items: center;
    padding: 0.9rem 1rem;
    border-bottom: 1px solid #252c30;
  }

  .ticket:last-child {
    border-bottom: 0;
  }

  .ticket-number {
    color: #69757c;
    font: 600 1.5rem/1 ui-monospace, monospace;
  }

  .ticket-copy {
    min-width: 0;
  }

  .ticket-copy a {
    color: inherit;
    text-decoration: none;
    font-weight: 600;
  }

  .ticket-copy p,
  .inbox-item p,
  .session small {
    margin: 0.25rem 0 0;
    color: #858f95;
    font-size: 0.75rem;
  }

  .frontier {
    margin: 0;
    border-top: 1px solid #2d3439;
    padding: 0.7rem 1rem;
    color: #d7a75d;
    font: 0.75rem/1.4 ui-monospace, monospace;
  }

  .inbox-item {
    padding: 1rem;
    border-bottom: 1px solid #252c30;
  }

  .inbox-item:last-child {
    border-bottom: 0;
  }

  .inbox-item header {
    display: flex;
    gap: 0.6rem;
    align-items: start;
  }

  .inbox-id {
    color: #d7a75d;
    font: 600 0.8rem/1.6 ui-monospace, monospace;
  }

  .inbox-answered,
  .inbox-forwarded {
    opacity: 0.55;
  }

  form {
    display: flex;
    gap: 0.4rem;
    margin-top: 0.75rem;
  }

  input {
    flex: 1;
    min-width: 0;
    border: 1px solid #3e484e;
    border-radius: 0.3rem;
    background: #101316;
    color: #e7e3da;
    padding: 0.4rem 0.6rem;
    font: 0.8rem/1.3 ui-sans-serif, system-ui, sans-serif;
  }

  .session {
    display: grid;
    grid-template-columns: 5rem minmax(0, 1fr) auto;
    gap: 0.75rem;
    align-items: center;
    padding: 0.7rem 1rem;
    border-bottom: 1px solid #252c30;
  }

  .session:last-child {
    border-bottom: 0;
  }

  .agent,
  .log-kind {
    color: #8ed2a5;
    font: 600 0.7rem/1.4 ui-monospace, monospace;
    text-transform: uppercase;
  }

  .session strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 0.8rem/1.4 ui-monospace, monospace;
  }

  .session small {
    grid-column: 2 / -1;
  }

  .logs ol {
    max-height: 22rem;
    overflow: auto;
  }

  .logs li {
    padding: 0.55rem 1rem;
    border-bottom: 1px solid #252c30;
    display: grid;
    grid-template-columns: 9rem minmax(0, 1fr);
    gap: 0.75rem;
  }

  .logs code {
    color: #9aa3a8;
    font: 0.7rem/1.4 ui-monospace, monospace;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .muted,
  .empty,
  .loading {
    color: #858f95;
    font-size: 0.8rem;
  }

  .empty,
  .loading {
    padding: 1rem;
  }

  @media (max-width: 900px) {
    main {
      padding: 1rem;
    }

    .masthead {
      align-items: start;
      flex-direction: column;
      gap: 1rem;
    }

    .vitals {
      justify-content: start;
    }

    .summary {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .floor-state {
      grid-column: span 2;
    }

    .usage,
    .columns {
      grid-template-columns: 1fr;
    }
  }
</style>
