<script lang="ts">
  import { clock } from "../lib/format.ts";
  import { app } from "../lib/store.svelte.ts";

  const activity = $derived(app.dashboard!.activity);
</script>

{#if activity.length}
  <section class="activity" aria-label="Floor activity">
    <h2>Floor activity</h2>
    <ol>
      {#each activity as a (a.session + a.at + a.text)}
        <li class:failed={a.failed}>
          <time>{clock(a.at)}</time>
          <span class="who" class:ops={a.who === "ops"}>{a.who}</span>
          <span class="what">{a.text}</span>
        </li>
      {/each}
    </ol>
  </section>
{/if}

<style>
  h2 {
    margin: 0 0 8px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--muted);
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: 13px;
  }
  li {
    display: grid;
    grid-template-columns: auto 34px minmax(0, 1fr);
    gap: 10px;
    padding: 3px 0;
  }
  time {
    color: var(--muted);
    font-family: var(--mono);
    font-size: 11.5px;
    padding-top: 1px;
  }
  .who {
    text-align: center;
    border-radius: 4px;
    font-size: 11.5px;
    background: var(--raised);
    color: var(--work);
    align-self: start;
  }
  .who.ops {
    color: var(--muted);
  }
  .what {
    overflow-wrap: anywhere;
    color: var(--soft);
  }
  li.failed .what {
    color: var(--ask);
  }
</style>
