import type { Dashboard, SessionView, TicketView } from "../api/types.ts";
import { nn } from "./format.ts";

export type Tone = "gate" | "ask" | "work" | "ready" | "wait" | "done" | "drop";
export type Lane = { ticket: TicketView; worker: SessionView | null; label: string; tone: Tone };
export type Group = { name: string; tone: Tone; lanes: Lane[] };

// A ticket's state in words, joined with the worker session that has it.
export function lane(ticket: TicketView, workers: SessionView[]): Lane {
  const worker =
    workers
      .filter((w) => w.ticket === ticket.number)
      .sort((a, b) => (b.doing_at ?? 0) - (a.doing_at ?? 0))[0] ?? null;
  const at = (label: string, tone: Tone): Lane => ({ ticket, worker, label, tone });
  switch (ticket.status) {
    case "needs-triage":
      return at("Needs approval", "gate");
    case "needs-info":
      return at("Question", "ask");
    case "ready-for-agent":
      return ticket.waiting_on.length
        ? at(`Waits on ${ticket.waiting_on.map(nn).join(", ")}`, "wait")
        : at("Ready", "ready");
    case "claimed":
      if (worker?.state === "busy") return at("Working", "work");
      if (worker) return at("Landing", "work");
      return at(ticket.route === "upstairs" ? "With the implementer" : "Claimed", "work");
    case "resolved":
      return at(ticket.commit ? `Landed ${ticket.commit.slice(0, 7)}` : "Landed", "done");
    case "wontfix":
      return at("Dropped", "drop");
    default:
      return at(ticket.status, "ready");
  }
}

export function lanes(dashboard: Dashboard): Lane[] {
  return dashboard.tickets.map((t) => lane(t, dashboard.floor.workers));
}

const ORDER: { name: string; tones: Tone[] }[] = [
  { name: "Needs you", tones: ["gate", "ask"] },
  { name: "Working", tones: ["work"] },
  { name: "Ready & waiting", tones: ["ready", "wait"] },
  { name: "Landed", tones: ["done"] },
  { name: "Dropped", tones: ["drop"] },
];

// Lanes ordered by attention: what needs you first, finished work last.
export function groups(all: Lane[]): Group[] {
  return ORDER.map((g) => ({
    name: g.name,
    tone: g.tones[0],
    lanes: all.filter((l) => g.tones.includes(l.tone)),
  })).filter((g) => g.lanes.length > 0);
}
