<script lang="ts">
  import type { PlannerEntry } from "../api/types.ts";

  let { entries }: { entries: PlannerEntry[] } = $props();

  let open = $state(false);
  let shown = $state<Record<number, boolean>>({});

  const failed = $derived(entries.filter((e) => e.failed).length);
  const helpers = $derived([...new Set(entries.map((e) => e.who))].filter((w) => w !== "planner"));
  const summary = $derived(
    entries.length === 1
      ? entries[0].text
      : `${entries.length} tool calls · ${entries
          .slice(-3)
          .map((e) => e.text)
          .join("  ·  ")}`,
  );

  function split(text: string) {
    const space = text.indexOf(" ");
    return space < 0 ? [text, ""] : [text.slice(0, space), text.slice(space + 1)];
  }
</script>

<div class="group" class:failed={failed > 0}>
  <button class="head" onclick={() => (open = !open)} aria-expanded={open}>
    <span class="chev" class:open>›</span>
    {#each helpers as who (who)}
      <span class="who">{who}</span>
    {/each}
    <span class="summary">{summary}</span>
    {#if failed}
      <span class="bad">{failed} blocked or failed</span>
    {/if}
  </button>
  {#if open}
    <ol>
      {#each entries as entry, i (i)}
        {@const [verb, rest] = split(entry.text)}
        <li class:failed={entry.failed}>
          <button
            class="row"
            disabled={!entry.detail}
            onclick={() => (shown[i] = !shown[i])}
            title={entry.detail ? "Show output" : ""}
          >
            {#if entry.who !== "planner"}<span class="who">{entry.who}</span>{/if}
            <span class="verb">{verb}</span>
            <span class="arg">{rest}</span>
          </button>
          {#if shown[i] && entry.detail}
            <pre>{entry.detail}</pre>
          {/if}
        </li>
      {/each}
    </ol>
  {/if}
</div>

<style>
  .group {
    margin: 2px 0;
    font-size: 13px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    text-align: left;
    border: 0;
    background: none;
    padding: 3px 6px;
    color: var(--muted);
    border-radius: 6px;
  }
  .chev {
    display: inline-block;
    width: 10px;
    transition: transform 0.12s;
    color: var(--muted);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .summary {
    font-family: var(--mono);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .who {
    font-size: 11px;
    color: var(--work);
    border: 1px solid color-mix(in srgb, var(--work) 35%, transparent);
    border-radius: 4px;
    padding: 0 5px;
    flex-shrink: 0;
  }
  .bad {
    color: var(--ask);
    flex-shrink: 0;
    font-size: 12px;
  }
  ol {
    list-style: none;
    margin: 2px 0 6px 16px;
    padding: 0 0 0 10px;
    border-left: 1px solid var(--line);
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: baseline;
    width: 100%;
    text-align: left;
    border: 0;
    background: none;
    padding: 2px 6px;
    font-family: var(--mono);
    font-size: 12px;
    border-radius: 5px;
  }
  .row:disabled {
    opacity: 1;
    cursor: default;
  }
  .verb {
    color: var(--soft);
    flex-shrink: 0;
  }
  .arg {
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  li.failed .verb,
  li.failed .arg {
    color: var(--ask);
  }
  pre {
    margin: 2px 0 6px 6px;
    padding: 8px 10px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 6px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 240px;
    overflow: auto;
    color: var(--soft);
  }
</style>
