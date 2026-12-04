<script lang="ts">
  import { ago, clock, money, nn, shortModel } from "../lib/format.ts";
  import { groups, lanes } from "../lib/lanes.ts";
  import { act, app, openTicket, ui } from "../lib/store.svelte.ts";

  const d = $derived(app.dashboard!);
  const grouped = $derived(groups(lanes(d)));
  const ops = $derived(d.floor.ops);
</script>

<section class="floor" aria-label="Floor">
  <div class="ops">
    <span class="dot" class:live={ops?.state === "busy"} class:good={ops !== null && ops.state !== "busy"}></span>
    <div class="ops-body">
      <div class="ops-line">
        <strong>ops</strong>
        {#if ops}
          <span class="model">{shortModel(ops.model)}</span>
          <span class="muted">{ops.state === "busy" ? "busy" : "idle"} · {money(ops.cost)}</span>
        {:else}
          <span class="muted">{d.floor.status}</span>
        {/if}
        {#if d.phase === "implementing"}
          <button
            class="ghost restart"
            disabled={app.busy !== ""}
            onclick={() => act("/api/resume")}
            title="Start a fresh ops session from the tracker on disk"
          >
            {ops ? "restart" : "start"}
          </button>
        {/if}
      </div>
      {#if ops?.doing}
        <div class="doing"><code>{ops.doing}</code><span>{ago(ops.doing_at, app.now)}</span></div>
      {/if}
      {#if d.floor.off_plan.length}
        <div class="warn">{d.floor.off_plan.length} session{d.floor.off_plan.length === 1 ? "" : "s"} off plan</div>
      {/if}
    </div>
  </div>

  <div class="lanes">
    {#if grouped.length === 0}
      <p class="empty">Tickets appear here once the planner writes them.</p>
    {/if}
    {#each grouped as g (g.name)}
      <h3 class="group tone-{g.tone}">{g.name}<span>{g.lanes.length}</span></h3>
      {#each g.lanes as l (l.ticket.number)}
        <button
          class="lane tone-{l.tone}"
          class:focused={ui.focus === l.ticket.number}
          class:open={ui.selected === l.ticket.number}
          data-ticket={l.ticket.number}
          onclick={() => openTicket(l.ticket.number)}
        >
          <span class="num">{nn(l.ticket.number)}</span>
          <span class="body">
            <span class="line">
              <span class="title">{l.ticket.title.replace(/^\d+:\s*/, "") || l.ticket.slug}</span>
              <span class="status">
                {#if l.tone === "work" && l.worker?.state === "busy"}<span class="dot live"></span>{/if}
                {l.label}
              </span>
            </span>
            <span class="sub">
              {#if l.worker}
                {l.worker.agent || l.ticket.tier} · <span class="model">{shortModel(l.worker.model)}</span> ·
                {money(l.worker.cost)}
              {:else}
                {l.ticket.route === "upstairs" ? "upstairs" : l.ticket.tier}
              {/if}
            </span>
            {#if l.tone === "work" && l.worker?.doing}
              <span class="doing"><code>{l.worker.doing}</code><span>{ago(l.worker.doing_at, app.now)}</span></span>
            {/if}
          </span>
        </button>
      {/each}
    {/each}
  </div>

  {#if d.activity.length}
    <details class="activity">
      <summary>Activity <span class="muted">{d.activity.length}</span></summary>
      <ol>
        {#each d.activity as a (a.session + a.at + a.text)}
          <li class:failed={a.failed}>
            <time>{clock(a.at)}</time>
            <span class="who" class:ops={a.who === "ops"}>{a.who}</span>
            <span class="what">{a.text}</span>
          </li>
        {/each}
      </ol>
    </details>
  {/if}
</section>

<style>
  .floor {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }
  .ops {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
  }
  .ops .dot {
    margin-top: 6px;
  }
  .ops-body {
    min-width: 0;
    flex: 1;
  }
  .ops-line {
    display: flex;
    gap: 8px;
    align-items: baseline;
    font-size: 13px;
  }
  .restart {
    margin-left: auto;
    font-size: 12.5px;
  }
  .model {
    font-family: var(--mono);
    font-size: 12px;
    color: var(--soft);
  }
  .doing {
    display: flex;
    gap: 8px;
    align-items: baseline;
    min-width: 0;
    margin-top: 2px;
    font-size: 12px;
    color: var(--muted);
  }
  .doing code {
    background: none;
    border: 0;
    padding: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--soft);
    min-width: 0;
  }
  .doing span {
    flex-shrink: 0;
  }
  .warn {
    color: var(--ask);
    font-size: 12.5px;
  }
  .lanes {
    flex: 1;
    overflow-y: auto;
    padding: 4px 10px 16px;
  }
  .empty {
    color: var(--muted);
    padding: 12px 6px;
  }
  .group {
    display: flex;
    justify-content: space-between;
    margin: 14px 6px 6px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--muted);
  }
  .group span {
    font-weight: 500;
  }
  .group.tone-gate {
    color: var(--gate);
  }
  .group.tone-work {
    color: var(--work);
  }
  .group.tone-done {
    color: var(--done);
  }
  .lane {
    display: flex;
    gap: 10px;
    width: 100%;
    text-align: left;
    align-items: flex-start;
    padding: 8px 10px;
    margin-bottom: 4px;
    border: 1px solid transparent;
    border-left: 3px solid var(--line-strong);
    border-radius: 8px;
    background: var(--panel);
  }
  .lane:hover {
    background: var(--raised);
  }
  .lane.focused {
    border-color: var(--line-strong);
  }
  .lane.open {
    border-color: var(--accent);
    background: var(--raised);
  }
  .lane.tone-gate {
    border-left-color: var(--gate);
  }
  .lane.tone-ask {
    border-left-color: var(--ask);
  }
  .lane.tone-work {
    border-left-color: var(--work);
  }
  .lane.tone-done {
    border-left-color: var(--done);
    padding-top: 5px;
    padding-bottom: 5px;
  }
  .lane.tone-wait,
  .lane.tone-drop {
    opacity: 0.75;
  }
  .num {
    font-family: var(--mono);
    color: var(--muted);
    font-size: 13px;
    padding-top: 1px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1;
  }
  .line {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    align-items: baseline;
  }
  .title {
    font-weight: 550;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .tone-done .title {
    color: var(--soft);
    font-weight: 450;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--muted);
    flex-shrink: 0;
  }
  .tone-gate .status {
    color: var(--gate);
  }
  .tone-ask .status {
    color: var(--ask);
  }
  .tone-work .status {
    color: var(--work);
  }
  .tone-done .status {
    color: var(--done);
    font-family: var(--mono);
  }
  .sub {
    font-size: 12px;
    color: var(--muted);
  }
  .tone-done .sub {
    display: none;
  }
  .activity {
    border-top: 1px solid var(--line);
    max-height: 40%;
    overflow-y: auto;
    font-size: 12.5px;
  }
  summary {
    padding: 8px 16px;
    cursor: pointer;
    color: var(--soft);
    position: sticky;
    top: 0;
    background: var(--bg);
  }
  .activity ol {
    list-style: none;
    margin: 0;
    padding: 0 0 8px;
  }
  .activity li {
    display: grid;
    grid-template-columns: auto 34px minmax(0, 1fr);
    gap: 8px;
    padding: 2px 16px;
  }
  .activity time {
    color: var(--muted);
    font-family: var(--mono);
    font-size: 11.5px;
  }
  .who {
    text-align: center;
    border-radius: 4px;
    font-size: 11.5px;
    background: var(--raised);
    color: var(--work);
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
