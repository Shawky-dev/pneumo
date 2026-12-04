<script lang="ts">
  import { act, app, copy } from "../lib/store.svelte.ts";

  let name = $state("");
  const home = $derived(app.home!);
  const valid = $derived(/^[a-z0-9-]+$/.test(name.trim()));
</script>

<main class="home">
  <div class="card">
    <div class="brand"><span class="logo" aria-hidden="true"></span>pneumo</div>
    <h1>What are we building?</h1>
    <p class="muted path"><code>{home.project}</code></p>
    {#if home.ready}
      <form
        onsubmit={(event) => {
          event.preventDefault();
          if (valid) void act("/api/feature/start", { name: name.trim() });
        }}
      >
        <input
          id="feature-name"
          bind:value={name}
          placeholder="feature-name"
          aria-label="Feature name"
          autocomplete="off"
          spellcheck="false"
        />
        <button class="primary" disabled={app.busy !== "" || !valid}>Start feature</button>
      </form>
      <p class="hint" class:bad={name.trim() !== "" && !valid}>
        {#if name.trim() !== "" && !valid}
          Lowercase letters, digits and dashes.
        {:else}
          Creates branch <code>pneumo/{name.trim() || "<name>"}</code> in its own worktree.
        {/if}
      </p>
      <ol class="next">
        <li>Start the feature here, or with <code>pneumo feature start</code>.</li>
        <li>
          Run
          <button class="ghost" onclick={() => copy("pneumo up")}><code>pneumo up</code></button>
          in your Claude Code pane and talk it through with the planner.
        </li>
        <li>Approve its tickets here; the floor builds them while you watch.</li>
      </ol>
    {:else}
      <p>This project isn't set up for Pneumo yet. In its main checkout:</p>
      <ol class="next">
        <li>Run <code>pneumo init</code>.</li>
        <li>Fill in <code>.pneumo/config.toml</code> and <code>.pneumo/conventions.md</code>.</li>
        <li>Commit them. This page picks it up on its own.</li>
      </ol>
    {/if}
    {#if app.problem}<p class="problem">{app.problem}</p>{/if}
  </div>
</main>

<style>
  .home {
    min-height: 100vh;
    display: grid;
    place-items: center;
    padding: 24px 16px;
    background: radial-gradient(ellipse at 50% -10%, color-mix(in srgb, var(--accent) 12%, transparent), transparent 60%);
  }
  .card {
    width: min(560px, 100%);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 16px;
    padding: 28px 28px 22px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 35%);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--soft);
    font-weight: 600;
  }
  .logo {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: radial-gradient(circle at 35% 35%, #b7ccff, var(--accent) 55%, #3d5fb8);
    box-shadow: 0 0 10px color-mix(in srgb, var(--accent) 45%, transparent);
  }
  h1 {
    font-size: 24px;
    margin: 18px 0 4px;
  }
  .path {
    margin: 0 0 18px;
    overflow-wrap: anywhere;
  }
  .path code {
    background: none;
    border: 0;
    padding: 0;
    color: var(--muted);
  }
  form {
    display: flex;
    gap: 8px;
  }
  form input {
    flex: 1;
    font-family: var(--mono);
    padding: 9px 12px;
  }
  .hint {
    margin: 8px 0 18px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .hint.bad {
    color: var(--ask);
  }
  .next {
    margin: 0;
    padding-left: 20px;
    color: var(--soft);
    display: grid;
    gap: 6px;
  }
  .next button {
    padding: 0 2px;
  }
  .problem {
    margin: 16px 0 0;
    color: var(--ask);
  }
</style>
