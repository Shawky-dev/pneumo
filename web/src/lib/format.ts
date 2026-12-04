export const nn = (n: number) => String(n).padStart(2, "0");

export function money(cost: number | null | undefined) {
  if (cost === null || cost === undefined) return "—";
  return `$${cost > 0 && cost < 0.01 ? cost.toFixed(3) : cost.toFixed(2)}`;
}

export function ago(ms: number | null | undefined, now: number) {
  if (!ms) return "";
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86400)}d`;
}

export function clock(ms: number) {
  return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
}

export function shortModel(model: string | null) {
  return (model ?? "unknown").replace(/^opencode-go\//, "").replace(/#default$/, "");
}

export function resets(seconds: number | null) {
  if (!seconds) return "";
  const when = new Date(seconds * 1000).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" });
  return `resets ${when}`;
}

export function diffClass(line: string) {
  if (line.startsWith("+++") || line.startsWith("---")) return "meta";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "del";
  if (line.startsWith("@@") || line.startsWith("diff ")) return "hunk";
  return "";
}

// Splits a tracker file into its frontmatter and body.
export function frontmatter(text: string): { front: string; body: string } {
  const match = text.match(/^---\n([\s\S]*?)\n---\n?/);
  return match ? { front: match[1], body: text.slice(match[0].length) } : { front: "", body: text };
}

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);
export const modKey = isMac ? "⌘" : "Ctrl";
