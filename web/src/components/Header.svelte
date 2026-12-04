<script lang="ts">
  import type { ProviderUsage } from "../api/types.ts";
  import { money, modKey, resets } from "../lib/format.ts";
  import { app, ui } from "../lib/store.svelte.ts";

  let { landed, total }: { landed: number; total: number } = $props();

  const d = $derived(app.dashboard!);

  function windows(usage: ProviderUsage) {
    const now = app.now / 1000;
    return usage.windows.filter((w) => !w.resets_at || w.resets_at > now);
  }
</script>

<header class="top">
  <div class="ident">
    <span class="logo" aria-hidden="true"></span>
    <span class="brand">pneumo</span>
    <span class="slash">/</span>
    <h1>{d.feature}</h1>
    <span class="chip phase-{d.phase}">{d.phase}</span>
    {#if total}
      <span class="landed" title="Tickets landed">
        <span class="bar"><span style="width: {(landed / total) * 100}%"></span></span>
        {landed}/{total}
      </span>
    {/if}
    <span class="muted">{d.pressure}{d.mode === "yolo" ? " · yolo" : ""}</span>
    {#if d.verdict !== "pending"}
      <span class="chip verdict-{d.verdict}">{d.verdict}</span>
    {/if}
  </div>
  <div class="spend">
    <span title="Measured from opencode's token counts at catalog prices">
      floor <b>{money(d.floor.cost)}</b>
    </span>
    {#if d.usage.claude.cost !== null}
      <span title="Estimate from Claude Code's status line">Claude <b>~{money(d.usage.claude.cost)}</b></span>
    {/if}
    {#each [{ name: "Claude", usage: d.usage.claude }, { name: "Go", usage: d.usage.opencode }] as provider (provider.name)}
      {#each windows(provider.usage) as w (w.label)}
        <span class="window" class:hot={w.used_percentage >= 80 || w.limited} title={resets(w.resets_at)}>
          {provider.name}
          {w.label}
          <span class="meter"><span style="width: {Math.min(100, w.used_percentage)}%"></span></span>
          {Math.round(w.used_percentage)}%
        </span>
      {/each}
    {/each}
    <button class="palette-button" onclick={() => (ui.palette = true)} title="Command palette">
      <kbd>{modKey}</kbd><kbd>K</kbd>
    </button>
  </div>
</header>

<style>
  .top {
    height: var(--header-h);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    white-space: nowrap;
    overflow: hidden;
  }
  .ident,
  .spend {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .logo {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: radial-gradient(circle at 35% 35%, #b7ccff, var(--accent) 55%, #3d5fb8);
    box-shadow: 0 0 10px color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .brand {
    color: var(--soft);
    font-weight: 600;
    letter-spacing: 0.02em;
  }
  .slash {
    color: var(--line-strong);
  }
  h1 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chip {
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    padding: 0 9px;
    font-size: 12px;
    color: var(--soft);
  }
  .phase-implementing {
    color: var(--work);
    border-color: color-mix(in srgb, var(--work) 50%, transparent);
  }
  .phase-review,
  .verdict-accepted {
    color: var(--done);
    border-color: color-mix(in srgb, var(--done) 50%, transparent);
  }
  .verdict-rework {
    color: var(--gate);
    border-color: color-mix(in srgb, var(--gate) 50%, transparent);
  }
  .landed {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--soft);
    font-size: 13px;
  }
  .bar,
  .meter {
    display: inline-block;
    height: 5px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .bar {
    width: 56px;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--done);
  }
  .spend {
    color: var(--muted);
    font-size: 12.5px;
  }
  .spend b {
    color: var(--text);
    font-weight: 600;
  }
  .window {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .meter {
    width: 36px;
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
  .palette-button {
    padding: 2px 6px;
    background: none;
    border-color: transparent;
  }
  @media (max-width: 1100px) {
    .window,
    .muted {
      display: none;
    }
  }
  @media (max-width: 700px) {
    .spend > span,
    .landed .bar,
    .brand,
    .slash {
      display: none;
    }
  }
</style>
