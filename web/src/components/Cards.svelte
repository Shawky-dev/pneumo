<script lang="ts">
  import { ago, nn } from "../lib/format.ts";
  import { markdown } from "../lib/markdown.ts";
  import { act, app, copy, openTicket } from "../lib/store.svelte.ts";

  let answers = $state<Record<string, string>>({});

  const d = $derived(app.dashboard!);
  const triage = $derived(d.tickets.filter((t) => t.status === "needs-triage"));
  const questions = $derived(d.inbox.filter((item) => item.status === "open"));
  const busyWorkers = $derived(d.floor.workers.some((w) => w.state === "busy"));
  // Nobody on the floor is moving while tickets wait for it.
  const stalled = $derived(
    d.phase === "implementing" &&
      d.frontier.length > 0 &&
      !busyWorkers &&
      (!d.floor.ops ||
        (d.floor.ops.state !== "busy" && app.now - (d.floor.ops.doing_at ?? 0) > 60_000)),
  );
  const floorTickets = $derived(triage.filter((t) => t.route === "floor").length);
</script>

{#if triage.length || questions.length || stalled || d.verdict === "accepted" || d.phase === "review"}
  <div class="cards">
    {#if triage.length}
      <article class="card gate">
        <header>
          <span class="kind">Approval</span>
          <span class="muted">{floorTickets} floor · {triage.length - floorTickets} upstairs</span>
        </header>
        <p>
          The planner cut <strong>{triage.length} ticket{triage.length === 1 ? "" : "s"}</strong>. Approving
          commits the plan and hands the floor tickets to ops.
        </p>
        <ul class="tickets">
          {#each triage.slice(0, 6) as t (t.number)}
            <li>
              <button class="ghost" onclick={() => openTicket(t.number)}>
                <span class="num">{nn(t.number)}</span>
                {t.title.replace(/^\d+:\s*/, "")}
              </button>
            </li>
          {/each}
          {#if triage.length > 6}<li class="muted">and {triage.length - 6} more</li>{/if}
        </ul>
        <div class="actions">
          <button class="primary" disabled={app.busy !== ""} onclick={() => act("/api/approve", { tickets: [] })}>
            Approve {triage.length === 1 ? "it" : `all ${triage.length}`}
          </button>
          <button onclick={() => openTicket(triage[0].number)}>Review</button>
        </div>
      </article>
    {/if}

    {#each questions as item (item.id)}
      <article class="card ask">
        <header>
          <span class="kind">Question from the floor</span>
          <span class="muted">{item.ticket} · tier {item.suggested_tier} suggested</span>
        </header>
        <div class="md">{@html markdown(item.question)}</div>
        <form
          class="answer"
          onsubmit={(event) => {
            event.preventDefault();
            void act("/api/answer", { inbox: item.id, text: answers[item.id] ?? "" }).then((ok) => {
              if (ok) answers[item.id] = "";
            });
          }}
        >
          <input
            id={`answer-${item.id}`}
            bind:value={answers[item.id]}
            placeholder="Answer for ops…"
            aria-label={`Answer inbox ${item.id}`}
            autocomplete="off"
          />
          <button class="primary" disabled={app.busy !== "" || !answers[item.id]?.trim()}>Answer</button>
          <button
            type="button"
            disabled={app.busy !== ""}
            onclick={() => act("/api/forward", { inbox: item.id })}
            title="The planner decides, and may amend the spec"
          >
            Send to planner
          </button>
        </form>
      </article>
    {/each}

    {#if stalled}
      <article class="card stall">
        <header>
          <span class="kind">Floor stopped</span>
          {#if d.floor.ops?.doing_at}<span class="muted">ops quiet for {ago(d.floor.ops.doing_at, app.now)}</span>{/if}
        </header>
        <p>
          {d.frontier.length} ticket{d.frontier.length === 1 ? " is" : "s are"} ready, but nothing on the floor is working.
        </p>
        <div class="actions">
          <button class="primary" disabled={app.busy !== ""} onclick={() => act("/api/resume")}>
            {d.floor.ops ? "Restart ops" : "Start ops"}
          </button>
        </div>
      </article>
    {/if}

    {#if d.verdict === "accepted"}
      <article class="card done">
        <header><span class="kind">Verdict: accepted</span></header>
        <p>
          Commit the final tracker and merge <code>pneumo/{d.feature}</code>. Then finish the feature: its worktree and
          branch go, and this page returns to the start screen.
        </p>
        <div class="actions">
          <button class="primary" disabled={app.busy !== ""} onclick={() => act("/api/feature/finish")}>
            Finish feature
          </button>
        </div>
      </article>
    {:else if d.phase === "review"}
      <article class="card done">
        <header>
          <span class="kind">Ready for review</span>
          {#if d.verdict === "rework"}<span class="muted">the rework tickets have landed</span>{/if}
        </header>
        <p>
          Every ticket is closed. The planner reviews next: it re-runs
          {#if d.verification}<code>{d.verification}</code>{:else}the verification{/if}, reads the reports and sets the
          verdict. Its findings come back here as tickets to approve.
        </p>
      </article>
    {/if}
  </div>
{:else}
  <div class="clear">
    {#if d.phase === "planning"}
      <p><strong>Planning.</strong> Talk it through with the planner in your Claude Code pane; its tickets come here for approval.</p>
      <button class="ghost" onclick={() => copy("pneumo up")}>copy <code>pneumo up</code></button>
    {:else}
      <p><strong>Nothing needs you.</strong> Approvals and questions from the floor show up here.</p>
    {/if}
  </div>
{/if}

<style>
  .cards {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .clear {
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius);
    padding: 14px 16px;
    color: var(--soft);
  }
  .clear p {
    margin: 0 0 4px;
  }
  .card {
    border: 1px solid var(--line-strong);
    border-left: 3px solid var(--gate);
    border-radius: var(--radius);
    background: var(--raised);
    padding: 12px 14px;
  }
  .card.ask {
    border-left-color: var(--ask);
  }
  .card.stall {
    border-left-color: var(--work);
  }
  .card.done {
    border-left-color: var(--done);
  }
  header {
    display: flex;
    gap: 10px;
    align-items: baseline;
    margin-bottom: 6px;
    font-size: 12.5px;
  }
  .kind {
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    font-size: 11.5px;
    color: var(--gate);
  }
  .ask .kind {
    color: var(--ask);
  }
  .stall .kind {
    color: var(--work);
  }
  .done .kind {
    color: var(--done);
  }
  p {
    margin: 0 0 8px;
  }
  .tickets {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    display: grid;
    gap: 1px;
  }
  .tickets button {
    color: var(--text);
    text-align: left;
    width: 100%;
  }
  .num {
    font-family: var(--mono);
    color: var(--muted);
    margin-right: 6px;
  }
  .actions,
  .answer {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .answer {
    margin-top: 8px;
  }
  .answer input {
    flex: 1 1 220px;
  }
</style>
