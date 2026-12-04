import type { ActionReply, Dashboard, EventView, HomeView, TicketDetail } from "../api/types.ts";

export type Tab = "ticket" | "report" | "diff";

// What the server says: one feature's dashboard, or the project's home.
export const app = $state({
  dashboard: null as Dashboard | null,
  home: null as HomeView | null,
  problem: "",
  notice: "",
  busy: "",
  now: Date.now(),
});

// What the person is looking at.
export const ui = $state({
  selected: null as number | null,
  detail: null as TicketDetail | null,
  tab: "ticket" as Tab,
  palette: false,
  help: false,
  // The lane the keyboard is on.
  focus: null as number | null,
  // Which pane shows on a narrow screen.
  pane: "planner" as "planner" | "floor",
});

let noticeTimer: ReturnType<typeof setTimeout> | undefined;

export function notify(message: string) {
  app.notice = message;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (app.notice = ""), 4000);
}

export function apply(event: EventView) {
  if (event.kind === "home" && event.home) {
    app.dashboard = null;
    app.home = event.home;
    app.problem = "";
    closeTicket();
  } else if (event.kind === "snapshot" && event.dashboard) {
    const before = app.dashboard?.tickets.find((t) => t.number === ui.selected);
    app.dashboard = event.dashboard;
    app.home = null;
    app.problem = "";
    const after = event.dashboard.tickets.find((t) => t.number === ui.selected);
    if (ui.selected !== null && (before?.status !== after?.status || before?.commit !== after?.commit)) {
      void loadDetail(ui.selected);
    }
  } else if (event.kind === "problem" && event.message) {
    app.problem = event.message;
  }
}

export async function refresh() {
  try {
    const response = await fetch("/api/state");
    if (!response.ok) throw new Error(await response.text());
    apply((await response.json()) as EventView);
  } catch (error) {
    app.problem = message(error);
  }
}

// Runs a core command through the server; true when it succeeded.
export async function act(path: string, body?: unknown): Promise<boolean> {
  app.busy = path;
  app.problem = "";
  try {
    const response = await fetch(path, {
      method: "POST",
      headers: body === undefined ? {} : { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    if (!response.ok) throw new Error(await response.text());
    notify(((await response.json()) as ActionReply).message);
    await refresh();
    return true;
  } catch (error) {
    app.problem = message(error);
    return false;
  } finally {
    app.busy = "";
  }
}

export async function openTicket(number: number, tab: Tab = "ticket") {
  ui.selected = number;
  ui.focus = number;
  ui.tab = tab;
  ui.pane = "floor";
  if (ui.detail?.number !== number) ui.detail = null;
  await loadDetail(number);
}

export function closeTicket() {
  ui.selected = null;
  ui.detail = null;
}

async function loadDetail(number: number) {
  try {
    const response = await fetch(`/api/ticket/${number}`);
    if (!response.ok) throw new Error(await response.text());
    const loaded = (await response.json()) as TicketDetail;
    if (ui.selected !== number) return;
    ui.detail = loaded;
    if (ui.tab !== "ticket" && !(ui.tab === "report" ? loaded.report : loaded.diff)) ui.tab = "ticket";
  } catch (error) {
    app.problem = message(error);
  }
}

export async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    notify(`Copied ${text}`);
  } catch {
    notify(`Run ${text}`);
  }
}

// Starts live updates; returns the function that stops them.
export function connect() {
  void refresh();
  const source = new EventSource("/api/events");
  source.onmessage = (event) => apply(JSON.parse(event.data) as EventView);
  source.onerror = () => (app.problem = "Live updates disconnected; reconnecting…");
  source.onopen = () => {
    if (app.problem.startsWith("Live updates")) app.problem = "";
  };
  const tick = setInterval(() => (app.now = Date.now()), 1000);
  return () => {
    source.close();
    clearInterval(tick);
  };
}

function message(error: unknown) {
  return String(error).replace(/^Error: /, "");
}
