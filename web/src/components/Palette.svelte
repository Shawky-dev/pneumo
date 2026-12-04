<script lang="ts">
  import { nn } from "../lib/format.ts";
  import { act, app, copy, openTicket, ui } from "../lib/store.svelte.ts";

  type Command = { label: string; hint?: string; run: () => void };

  let query = $state("");
  let index = $state(0);
  let input: HTMLInputElement | undefined = $state();

  function focusAnswer(id: string) {
    ui.pane = "desk";
    setTimeout(() => document.getElementById(`answer-${id}`)?.focus(), 0);
  }

  const commands = $derived.by(() => {
    const list: Command[] = [];
    const d = app.dashboard;
    if (d) {
      const triage = d.tickets.filter((t) => t.status === "needs-triage");
      if (triage.length) {
        list.push({
          label: `Approve ${triage.length} ticket${triage.length === 1 ? "" : "s"}`,
          hint: "commits the plan, hands it to ops",
          run: () => void act("/api/approve", { tickets: [] }),
        });
      }
      for (const item of d.inbox.filter((i) => i.status === "open")) {
        list.push({ label: `Answer the question on ${item.ticket}`, hint: `inbox ${item.id}`, run: () => focusAnswer(item.id) });
        list.push({
          label: `Send the question on ${item.ticket} to the planner`,
          hint: `inbox ${item.id}`,
          run: () => void act("/api/forward", { inbox: item.id }),
        });
      }
      if (d.phase === "implementing") {
        list.push({
          label: d.floor.ops ? "Restart ops" : "Start ops",
          hint: "fresh ops session from the tracker",
          run: () => void act("/api/resume"),
        });
      }
      for (const t of d.tickets) {
        list.push({ label: `Open ${nn(t.number)} ${t.title.replace(/^\d+:\s*/, "")}`, hint: t.status, run: () => openTicket(t.number) });
        if (t.commit) {
          list.push({ label: `Diff of ${nn(t.number)}`, hint: t.commit.slice(0, 7), run: () => openTicket(t.number, "diff") });
        }
      }
      if (d.verdict === "accepted") {
        list.push({
          label: "Finish the feature",
          hint: "after merging: removes its worktree and branch",
          run: () => void act("/api/feature/finish"),
        });
      }
      list.push({ label: "Copy pneumo up", hint: "start the planner in your Claude Code pane", run: () => void copy("pneumo up") });
    } else if (app.home?.ready) {
      list.push({
        label: "Start a feature",
        hint: "name it on the home screen",
        run: () => setTimeout(() => document.getElementById("feature-name")?.focus(), 0),
      });
    }
    list.push({ label: "Keyboard shortcuts", hint: "?", run: () => (ui.help = true) });
    return list;
  });

  const matches = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return commands.filter((c) => words.every((w) => `${c.label} ${c.hint ?? ""}`.toLowerCase().includes(w)));
  });

  $effect(() => {
    void query;
    index = 0;
  });

  $effect(() => {
    input?.focus();
  });

  function run(command: Command | undefined) {
    if (!command) return;
    ui.palette = false;
    command.run();
  }

  function onKey(event: KeyboardEvent) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      index = Math.min(matches.length - 1, index + 1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      index = Math.max(0, index - 1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      run(matches[index]);
    }
  }
</script>

<div class="scrim" role="presentation" onclick={() => (ui.palette = false)}></div>
<div class="palette" role="dialog" aria-label="Command palette">
  <input
    bind:this={input}
    bind:value={query}
    onkeydown={onKey}
    placeholder="Type a command or a ticket…"
    aria-label="Command"
    autocomplete="off"
  />
  <ul role="listbox">
    {#each matches as command, i (command.label)}
      <li>
        <button
          class:active={i === index}
          role="option"
          aria-selected={i === index}
          onmouseenter={() => (index = i)}
          onclick={() => run(command)}
        >
          <span>{command.label}</span>
          {#if command.hint}<span class="hint">{command.hint}</span>{/if}
        </button>
      </li>
    {:else}
      <li class="none">No matching command</li>
    {/each}
  </ul>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 45%);
    z-index: 20;
  }
  .palette {
    position: fixed;
    top: 14vh;
    left: 50%;
    transform: translateX(-50%);
    width: min(600px, calc(100vw - 32px));
    background: var(--panel);
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    box-shadow: 0 24px 64px rgb(0 0 0 / 55%);
    z-index: 21;
    overflow: hidden;
  }
  input {
    width: 100%;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    background: none;
    padding: 14px 16px;
    font-size: 15px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 6px;
    max-height: 50vh;
    overflow-y: auto;
  }
  button {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    text-align: left;
    border: 0;
    background: none;
    padding: 8px 10px;
    border-radius: 7px;
  }
  button.active {
    background: var(--hover);
  }
  .hint {
    color: var(--muted);
    font-size: 12.5px;
    flex-shrink: 0;
  }
  .none {
    color: var(--muted);
    padding: 8px 10px;
  }
</style>
