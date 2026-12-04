<script lang="ts">
  import { tick } from "svelte";

  import type { PlannerEntry } from "../api/types.ts";
  import { ago, clock } from "../lib/format.ts";
  import { markdown } from "../lib/markdown.ts";
  import { app, copy } from "../lib/store.svelte.ts";
  import Cards from "./Cards.svelte";
  import ToolGroup from "./ToolGroup.svelte";

  type Item = { kind: "entry"; entry: PlannerEntry } | { kind: "tools"; entries: PlannerEntry[] };

  const planner = $derived(app.dashboard!.planner);
  // Consecutive tool calls fold into one group.
  const items = $derived.by(() => {
    const out: Item[] = [];
    for (const entry of planner.entries) {
      const last = out[out.length - 1];
      if (entry.kind !== "tool") out.push({ kind: "entry", entry });
      else if (last?.kind === "tools") last.entries.push(entry);
      else out.push({ kind: "tools", entries: [entry] });
    }
    return out;
  });

  const STATES: Record<string, string> = {
    absent: "not started",
    working: "working",
    idle: "your turn",
    "needs-you": "waiting for you in the terminal",
  };

  let scroller: HTMLElement | undefined = $state();
  let pinned = true;

  function onScroll() {
    if (scroller) pinned = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
  }

  $effect(() => {
    void planner.entries.length;
    void planner.state;
    if (pinned) void tick().then(() => scroller?.scrollTo({ top: scroller.scrollHeight }));
  });
</script>

<section class="planner" aria-label="Planner">
  <div class="timeline" bind:this={scroller} onscroll={onScroll}>
    {#if !planner.entries.length}
      <div class="empty">
        <p class="big">Plan the feature with the planner.</p>
        <p class="muted">
          It runs in your Claude Code pane; its conversation shows up here as you talk. Start it with
        </p>
        <button class="cmd" onclick={() => copy("pneumo up")} title="Copy">
          <code>pneumo up</code><span class="muted">copy</span>
        </button>
        <p class="muted small">
          Type <code>/to-spec</code> and <code>/to-tickets</code> there when the planner asks.
        </p>
      </div>
    {/if}
    {#each items as item, i (i)}
      {#if item.kind === "tools"}
        <ToolGroup entries={item.entries} />
      {:else if item.entry.kind === "you"}
        <div class="you">
          <div class="bubble">{item.entry.text}</div>
          <time>{clock(item.entry.at)}</time>
        </div>
      {:else if item.entry.kind === "planner"}
        <div class="reply">
          <div class="meta"><span class="name">planner</span><time>{clock(item.entry.at)}</time></div>
          <div class="md">{@html markdown(item.entry.text)}</div>
        </div>
      {:else if item.entry.kind === "waiting"}
        <div class="waiting">
          <span class="dot warn"></span>
          {item.entry.text}. Answer it in your Claude Code pane.
        </div>
      {/if}
    {/each}
    {#if planner.state === "working"}
      <div class="thinking">
        <span class="dots"><i></i><i></i><i></i></span>
        working · {ago(planner.since, app.now)}
      </div>
    {/if}
  </div>
  <Cards />
  <footer class="status">
    <span
      class="dot"
      class:live={planner.state === "working"}
      class:good={planner.state === "idle"}
      class:warn={planner.state === "needs-you"}
    ></span>
    <span>Planner <strong>{STATES[planner.state] ?? planner.state}</strong></span>
    {#if planner.since && planner.state !== "working"}
      <span class="muted">· {ago(planner.since, app.now)} ago</span>
    {/if}
    <span class="muted where">· you talk to it in your Claude Code pane</span>
  </footer>
</section>

<style>
  .planner {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    border-right: 1px solid var(--line);
  }
  .timeline {
    flex: 1;
    overflow-y: auto;
    padding: 20px 20px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .timeline > :global(*) {
    max-width: 820px;
    width: 100%;
    margin-left: auto;
    margin-right: auto;
  }
  .you {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    margin: 10px 0 4px;
  }
  .bubble {
    background: var(--raised);
    border: 1px solid var(--line-strong);
    border-radius: 14px 14px 4px 14px;
    padding: 8px 14px;
    max-width: 80%;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  time {
    color: var(--muted);
    font-size: 11.5px;
  }
  .reply {
    margin: 6px 0;
  }
  .meta {
    display: flex;
    gap: 8px;
    align-items: baseline;
    margin-bottom: 4px;
  }
  .name {
    font-weight: 600;
    color: var(--accent);
    font-size: 12.5px;
  }
  .waiting {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 8px 12px;
    border: 1px solid color-mix(in srgb, var(--gate) 45%, transparent);
    border-radius: 8px;
    color: var(--gate);
    margin: 6px 0;
  }
  .thinking {
    display: flex;
    gap: 8px;
    align-items: center;
    color: var(--muted);
    font-size: 12.5px;
    padding: 4px 6px;
  }
  .dots {
    display: inline-flex;
    gap: 3px;
  }
  .dots i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--work);
    animation: bounce 1.2s infinite ease-in-out;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.15s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes bounce {
    0%,
    80%,
    100% {
      opacity: 0.25;
      transform: translateY(0);
    }
    40% {
      opacity: 1;
      transform: translateY(-3px);
    }
  }
  .empty {
    margin: auto;
    text-align: center;
    max-width: 440px;
  }
  .empty p {
    margin: 0 0 10px;
  }
  .big {
    font-size: 17px;
    font-weight: 600;
  }
  .small {
    font-size: 12.5px;
    margin-top: 14px !important;
  }
  .cmd {
    display: inline-flex;
    gap: 12px;
    align-items: center;
    padding: 8px 14px;
    font-size: 14px;
  }
  .cmd code {
    background: none;
    border: 0;
    font-size: 14px;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 20px;
    border-top: 1px solid var(--line);
    font-size: 12.5px;
    white-space: nowrap;
    overflow: hidden;
  }
  .status strong {
    font-weight: 600;
  }
  @media (max-width: 700px) {
    .where {
      display: none;
    }
  }
</style>
