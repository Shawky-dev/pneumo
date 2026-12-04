<script lang="ts">
  import { modKey } from "../lib/format.ts";
  import { ui } from "../lib/store.svelte.ts";

  const keys: [string[], string][] = [
    [[modKey, "K"], "Command palette"],
    [["n"], "Next thing that needs you"],
    [["j", "k"], "Move between tickets"],
    [["Enter"], "Open the ticket"],
    [["1–9"], "Open ticket 01–09"],
    [["d"], "Diff of the open ticket"],
    [["Esc"], "Close the ticket or this sheet"],
    [["?"], "This sheet"],
  ];
</script>

<div class="scrim" role="presentation" onclick={() => (ui.help = false)}></div>
<div class="help" role="dialog" aria-label="Keyboard shortcuts">
  <h2>Keyboard</h2>
  <dl>
    {#each keys as [combo, what] (what)}
      <dt>{#each combo as key (key)}<kbd>{key}</kbd>{/each}</dt>
      <dd>{what}</dd>
    {/each}
  </dl>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 45%);
    z-index: 20;
  }
  .help {
    position: fixed;
    top: 18vh;
    left: 50%;
    transform: translateX(-50%);
    width: min(420px, calc(100vw - 32px));
    background: var(--panel);
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    padding: 16px 20px;
    z-index: 21;
    box-shadow: 0 24px 64px rgb(0 0 0 / 55%);
  }
  h2 {
    margin: 0 0 12px;
    font-size: 15px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 8px 16px;
    margin: 0;
  }
  dt {
    display: flex;
    gap: 4px;
  }
  dd {
    margin: 0;
    color: var(--soft);
  }
</style>
