import type { Component } from "svelte";

/** One configuration item waiting for the user's trust, as the island lists it. */
export type IslandTrustRow = {
  key: string;
  name: string;
  /** "Sub-agent profile", "Skill". */
  kindLabel: string;
  scopeLabel: "User" | "Project";
  icon: Component;
  /** The first broad item's short form, in warning tone: "Runs without asking". */
  risk?: string;
  /** "changed 2m ago", "added just now". */
  changed?: string;
};

/** One conversation waiting for the user's answer. */
export type IslandConversationRow = {
  key: string;
  conversationId: string;
  title: string;
  project?: string;
  /** "asks a question", "waits for your approval". */
  waits: string;
  /** "2m ago", "just now". */
  time: string;
  icon: Component;
};

/** Long-running work: file operations, maintenance. Neutral, never waits for the user. */
export type IslandWorkRow = {
  /** The activity id. */
  key: string;
  /** "Copying 12 items" while running; "Copied 12 items" once done. */
  title: string;
  /** The current item or phase while running; the error once failed. */
  detail?: string;
  status: "running" | "succeeded" | "failed" | "cancelled";
  progress?: { completed: number; total: number };
  cancellable: boolean;
  undoable: boolean;
  icon: Component;
  /** Extra facts behind a disclosure (maintenance: what was removed). */
  facts?: readonly string[];
};

/** "3/12" for multi-item work, nothing for one item. */
export function workCount(row: Pick<IslandWorkRow, "progress">): string {
  const progress = row.progress;
  return progress && progress.total > 1
    ? `${Math.min(progress.completed, progress.total)}/${progress.total}`
    : "";
}

/** The compact label: "3/12" for one, "2 · 42%" for several running. */
export function workCompactLabel(rows: readonly IslandWorkRow[]): string {
  if (rows.length === 1) return workCount(rows[0]!);
  const measured = rows.filter((row) => row.progress);
  const total = measured.reduce((sum, row) => sum + row.progress!.total, 0);
  const done = measured.reduce(
    (sum, row) => sum + Math.min(row.progress!.completed, row.progress!.total),
    0,
  );
  return total > 0
    ? `${rows.length} · ${Math.round((done / total) * 100)}%`
    : String(rows.length);
}

/** The two levels that wait for the user; trust is the higher one. */
export type IslandLevel = "trust" | "conversation";

/** The highest level waiting: its tone and count drive the compact bell. */
export function highestLevel(counts: {
  trust: number;
  conversations: number;
}): IslandLevel | undefined {
  if (counts.trust > 0) return "trust";
  if (counts.conversations > 0) return "conversation";
  return undefined;
}

export type IslandArrivalRow =
  | { level: "trust"; row: IslandTrustRow }
  | { level: "conversation"; row: IslandConversationRow }
  | { level: "work"; row: IslandWorkRow };

/** "just now", "5m ago" from the compact relative label. */
export function agoLabel(relative: string): string {
  if (!relative) return "";
  return relative === "now" ? "just now" : `${relative} ago`;
}

/** The marker's text: "3 waiting for your review". */
export function waitingLabel(count: number): string {
  return `${count} waiting for your review`;
}
