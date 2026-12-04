<script lang="ts">
  import { onMount } from "svelte";

  import Drawer from "./components/Drawer.svelte";
  import Floor from "./components/Floor.svelte";
  import Header from "./components/Header.svelte";
  import Help from "./components/Help.svelte";
  import Home from "./components/Home.svelte";
  import Activity from "./components/Activity.svelte";
  import Cards from "./components/Cards.svelte";
  import Palette from "./components/Palette.svelte";
  import { groups, lanes } from "./lib/lanes.ts";
  import { app, closeTicket, connect, openTicket, ui } from "./lib/store.svelte.ts";

  onMount(connect);

  const d = $derived(app.dashboard);
  const order = $derived(d ? groups(lanes(d)).flatMap((g) => g.lanes.map((l) => l.ticket.number)) : []);
  const landed = $derived(d ? d.tickets.filter((t) => t.status === "resolved").length : 0);
  const needs = $derived(
    d
      ? (d.tickets.some((t) => t.status === "needs-triage") ? 1 : 0) + d.inbox.filter((i) => i.status === "open").length
      : 0,
  );
  const title = $derived(
    d ? `${needs ? `⚑${needs} · ` : ""}${d.tickets.length ? `${landed}/${d.tickets.length} · ` : ""}${d.feature}` : "Pneumo",
  );

  function move(step: number) {
    if (!order.length) return;
    const at = ui.focus === null ? -1 : order.indexOf(ui.focus);
    const next = order[Math.max(0, Math.min(order.length - 1, at + step))];
    ui.focus = next;
    ui.pane = "floor";
    document.querySelector(`[data-ticket="${next}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function nextNeed() {
    ui.pane = "desk";
    setTimeout(() => {
      const target = document.querySelector<HTMLElement>(".cards input, .cards button.primary");
      target?.scrollIntoView({ block: "nearest" });
      target?.focus();
    }, 0);
  }

  function onKey(event: KeyboardEvent) {
    const mod = event.metaKey || event.ctrlKey;
    if (mod && event.key.toLowerCase() === "k") {
      event.preventDefault();
      ui.palette = !ui.palette;
      return;
    }
    if (event.key === "Escape") {
      if (ui.palette) ui.palette = false;
      else if (ui.help) ui.help = false;
      else if (ui.selected !== null) closeTicket();
      else (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    if (ui.palette || ui.help || mod || event.altKey || !d) return;
    if ((event.target as HTMLElement).closest("input, textarea, select, [contenteditable]")) return;
    switch (event.key) {
      case "j":
        move(1);
        break;
      case "k":
        move(-1);
        break;
      case "Enter":
        if (ui.focus !== null && !(event.target as HTMLElement).closest("button")) void openTicket(ui.focus);
        break;
      case "d": {
        const n = ui.selected ?? ui.focus;
        if (n !== null) void openTicket(n, "diff");
        break;
      }
      case "n":
        nextNeed();
        break;
      case "?":
        ui.help = true;
        break;
      default:
        if (/^[1-9]$/.test(event.key) && d.tickets.some((t) => t.number === Number(event.key))) {
          void openTicket(Number(event.key));
        }
    }
  }
</script>

<svelte:window onkeydown={onKey} />
<svelte:head><title>{title}</title></svelte:head>

{#if d}
  <div class="shell">
    <Header {landed} total={d.tickets.length} />
    <nav class="switch" aria-label="Pane">
      <button aria-pressed={ui.pane === "desk"} onclick={() => (ui.pane = "desk")}>
        Needs you{needs ? ` ⚑${needs}` : ""}
      </button>
      <button aria-pressed={ui.pane === "floor"} onclick={() => (ui.pane = "floor")}>
        Floor {landed}/{d.tickets.length}
      </button>
    </nav>
    <main class="desk" data-pane={ui.pane}>
      <section class="main" aria-label="Needs you">
        <Cards />
        <Activity />
      </section>
      <div class="rail">
        <Floor />
        {#if ui.selected !== null}<Drawer />{/if}
      </div>
    </main>
  </div>
{:else if app.home}
  <Home />
{:else}
  <p class="loading">{app.problem || "Reading the tracker…"}</p>
{/if}

{#if ui.palette}<Palette />{/if}
{#if ui.help}<Help />{/if}

<div class="toasts" aria-live="polite">
  {#if app.problem && d}
    <div class="toast bad">
      {app.problem}
      <button class="ghost" onclick={() => (app.problem = "")} aria-label="Dismiss">✕</button>
    </div>
  {/if}
  {#if app.notice}<div class="toast">{app.notice}</div>{/if}
</div>

<style>
  .shell {
    height: 100vh;
    display: flex;
    flex-direction: column;
  }
  .desk {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(380px, 1fr);
  }
  .main {
    min-height: 0;
    overflow-y: auto;
    padding: 20px 24px 32px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    border-right: 1px solid var(--line);
  }
  .main > :global(*) {
    width: 100%;
    max-width: 820px;
    margin: 0 auto;
  }
  .rail {
    position: relative;
    min-height: 0;
    min-width: 0;
    background: var(--bg);
  }
  .switch {
    display: none;
  }
  @media (max-width: 900px) {
    .desk {
      grid-template-columns: minmax(0, 1fr);
    }
    .desk[data-pane="desk"] .rail,
    .desk[data-pane="floor"] .main {
      display: none;
    }
    .switch {
      display: flex;
      gap: 4px;
      padding: 6px 16px;
      border-bottom: 1px solid var(--line);
    }
    .switch button {
      flex: 1;
      border-color: transparent;
      background: none;
      color: var(--muted);
    }
    .switch button[aria-pressed="true"] {
      background: var(--raised);
      color: var(--text);
    }
  }
  .loading {
    padding: 40px 20px;
    color: var(--muted);
  }
  .toasts {
    position: fixed;
    bottom: 16px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 30;
    width: max-content;
    max-width: calc(100vw - 32px);
  }
  .toast {
    background: var(--raised);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    padding: 8px 14px;
    box-shadow: 0 12px 32px rgb(0 0 0 / 45%);
    display: flex;
    gap: 10px;
    align-items: center;
    animation: rise 0.18s ease-out;
  }
  .toast.bad {
    border-color: color-mix(in srgb, var(--ask) 60%, transparent);
    color: var(--ask);
  }
  @keyframes rise {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
