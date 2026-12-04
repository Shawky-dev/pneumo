<script lang="ts">
  import { diffClass, frontmatter, nn } from "../lib/format.ts";
  import { lane } from "../lib/lanes.ts";
  import { markdown } from "../lib/markdown.ts";
  import { app, closeTicket, ui } from "../lib/store.svelte.ts";

  const d = $derived(app.dashboard!);
  const ticket = $derived(d.tickets.find((t) => t.number === ui.selected));
  const state = $derived(ticket ? lane(ticket, d.floor.workers) : null);
  const doc = $derived(ui.detail ? frontmatter(ui.tab === "report" ? (ui.detail.report ?? "") : ui.detail.ticket) : null);
</script>

<aside class="drawer" aria-label="Ticket">
  <header>
    <div class="title">
      <span class="num">{nn(ui.selected ?? 0)}</span>
      <h2>{ticket?.title.replace(/^\d+:\s*/, "") ?? ""}</h2>
    </div>
    <button class="ghost" onclick={closeTicket} aria-label="Close ticket" title="Close (Esc)">✕</button>
  </header>
  {#if ticket && state}
    <dl class="facts">
      <dt>status</dt>
      <dd class="tone-{state.tone}">{state.label}</dd>
      <dt>route</dt>
      <dd>{ticket.route} · {ticket.tier}</dd>
      <dt>verify</dt>
      <dd><code>{ticket.verify}</code></dd>
      <dt>touches</dt>
      <dd class="touches">
        {#each ticket.touches as path (path)}<code>{path}</code>{/each}
      </dd>
    </dl>
  {/if}
  <div class="tabs" role="tablist">
    <button role="tab" aria-selected={ui.tab === "ticket"} onclick={() => (ui.tab = "ticket")}>Ticket</button>
    <button role="tab" aria-selected={ui.tab === "report"} disabled={!ui.detail?.report} onclick={() => (ui.tab = "report")}>
      Report
    </button>
    <button role="tab" aria-selected={ui.tab === "diff"} disabled={!ui.detail?.diff} onclick={() => (ui.tab = "diff")}>
      Diff
    </button>
  </div>
  <div class="content">
    {#if !ui.detail}
      <p class="muted">Loading…</p>
    {:else if ui.tab === "diff" && ui.detail.diff}
      <pre class="diff">{#each ui.detail.diff.split("\n") as line, i (i)}<span class={diffClass(line)}>{line}
</span>{/each}</pre>
    {:else if doc}
      {#if doc.front}<pre class="front">{doc.front}</pre>{/if}
      <div class="md">{@html markdown(doc.body)}</div>
    {/if}
  </div>
</aside>

<style>
  .drawer {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border-left: 1px solid var(--line);
    box-shadow: -12px 0 32px rgb(0 0 0 / 35%);
    z-index: 3;
    animation: slide 0.16s ease-out;
  }
  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 8px;
    padding: 14px 16px 6px;
  }
  .title {
    display: flex;
    gap: 10px;
    align-items: baseline;
    min-width: 0;
  }
  .num {
    font-family: var(--mono);
    color: var(--muted);
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  .facts {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 3px 12px;
    margin: 6px 16px 10px;
    font-size: 12.5px;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .touches {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tone-gate {
    color: var(--gate);
  }
  .tone-ask {
    color: var(--ask);
  }
  .tone-work {
    color: var(--work);
  }
  .tone-done {
    color: var(--done);
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 0 12px;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    border: 0;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: none;
    padding: 6px 10px;
    color: var(--muted);
  }
  .tabs button[aria-selected="true"] {
    border-bottom-color: var(--accent);
    color: var(--text);
    font-weight: 600;
  }
  .content {
    flex: 1;
    overflow: auto;
    padding: 14px 16px 24px;
  }
  .front {
    margin: 0 0 12px;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--bg);
    border: 1px solid var(--line);
    color: var(--muted);
    white-space: pre-wrap;
  }
  .diff {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 12px;
  }
  .diff span {
    display: block;
    padding: 0 6px;
  }
  .diff .add {
    background: var(--add);
    color: #a8e6bd;
  }
  .diff .del {
    background: var(--del);
    color: #f0b4ad;
  }
  .diff .meta {
    color: var(--muted);
  }
  .diff .hunk {
    color: var(--accent);
    margin-top: 6px;
  }
</style>
