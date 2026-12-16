import { isTerminalToolStatus } from "@nervekit/contracts/events";
import type { ToolCallTranscriptRecord } from "../state/tool-types";
import { toolPresentationCached } from "../tools/views/tool-presentation";
import { parseToolViewCached } from "../tools/views/tool-result-view";
import type {
  ToolFoldNode,
  TranscriptDisplayNode,
} from "./transcript-presentation";

/** The latest turn keeps this many recent tool calls as full cards. */
const RECENT_TOOL_CALLS = 3;

/** Tools that carry the user's own input stay visible in every turn. */
const ALWAYS_VISIBLE_TOOLS = new Set(["ask_user", "plan_present"]);

type FoldMember = ToolFoldNode["items"][number];

function isUserMessage(node: TranscriptDisplayNode): boolean {
  return node.kind === "message" && node.item.role === "user";
}

/** Settled, non-interactive calls and finished reasoning can fold. */
function foldable(node: TranscriptDisplayNode): node is FoldMember {
  if (node.kind === "thinking_group") {
    return node.items.every((member) => !member.item.live || member.item.done);
  }
  if (node.kind !== "tool" || node.draft || !node.toolCall) return false;
  if (ALWAYS_VISIBLE_TOOLS.has(node.toolCall.toolName)) return false;
  return isTerminalToolStatus(node.toolCall.status);
}

/**
 * Folds runs of settled tool calls and reasoning between messages into
 * `tool_fold` nodes. The `keepRecent` most recent calls of the conversation,
 * and everything after the first of them, stay as they are, whichever turn
 * they belong to: a new prompt folds nothing, and older calls are taken in
 * only as new ones arrive. Members in `stayFolded` (keys already taken in)
 * never come back out, even while a call is between its draft and its
 * stored record. Calls still in flight, interactive tools and notices are
 * never folded.
 */
export function foldToolActivity(
  nodes: readonly TranscriptDisplayNode[],
  keepRecent: number,
  stayFolded: ReadonlySet<string> = new Set(),
): TranscriptDisplayNode[] {
  const windowStart =
    keepRecent > 0 ? recentWindowStart(nodes, keepRecent) : nodes.length;
  return foldRuns(
    nodes,
    (node, index): node is FoldMember =>
      foldable(node) && (index < windowStart || stayFolded.has(node.key)),
  );
}

/** Index of the `keepRecent`-th last tool call, or 0 with fewer calls. */
function recentWindowStart(
  nodes: readonly TranscriptDisplayNode[],
  keepRecent: number,
): number {
  let seen = 0;
  for (let index = nodes.length - 1; index >= 0; index -= 1) {
    if (nodes[index]!.kind !== "tool") continue;
    seen += 1;
    if (seen === keepRecent) return index;
  }
  return 0;
}

/**
 * Where the live part of a transcript starts: at the user message before
 * the recent window, so earlier turns fold once while the window stays
 * live. Every node before the returned index is outside the window.
 */
export function liveTranscriptStart(
  nodes: readonly TranscriptDisplayNode[],
): number {
  const lastUser = nodes.findLastIndex(isUserMessage);
  // With fewer calls than the window, it reaches back to the first call.
  const tools = nodes.flatMap((node, index) =>
    node.kind === "tool" ? [index] : [],
  );
  const windowStart = tools.at(-RECENT_TOOL_CALLS) ?? tools[0] ?? lastUser;
  const anchor = Math.min(windowStart, lastUser);
  return Math.max(
    0,
    nodes.findLastIndex(
      (node, index) => index <= anchor && isUserMessage(node),
    ),
  );
}

/** Groups consecutive members accepted by `folds` into `tool_fold` nodes. */
function foldRuns(
  nodes: readonly TranscriptDisplayNode[],
  folds: (node: TranscriptDisplayNode, index: number) => node is FoldMember,
): TranscriptDisplayNode[] {
  const result: TranscriptDisplayNode[] = [];
  let run: FoldMember[] = [];
  const flush = () => {
    if (run.length > 0) {
      result.push({
        kind: "tool_fold",
        key: `fold:${run[0]!.key}`,
        items: run,
      });
    }
    run = [];
  };
  nodes.forEach((node, index) => {
    if (folds(node, index)) {
      run.push(node);
      return;
    }
    flush();
    result.push(node);
  });
  flush();
  return result;
}

export type LiveFold = {
  nodes: TranscriptDisplayNode[];
  /** The oldest member due to be taken in; `admit` it to fold it. */
  next: string | undefined;
  /** When `next` may be admitted, on the clock passed to `fold`. */
  nextAt: number;
};

/**
 * Pacing of the recent window. Each card stays readable for a while, and
 * cards leave about as fast as new ones arrive, so the window keeps its
 * size without snapping. Only a real burst (more cards waiting than the
 * window holds) drains quickly, so the transcript never piles up.
 */
export const ABSORB_PACING = {
  /** Least time a call shows as a full card before it may fold. */
  minDwellMs: 2500,
  /** Bounds of the gap between two absorptions, which follows arrivals. */
  minGapMs: 700,
  maxGapMs: 2000,
  /** Gap while draining a burst. */
  burstGapMs: 250,
  /** More members waiting than this is a burst. */
  burstBacklog: RECENT_TOOL_CALLS,
  /**
   * After a run ends, the last calls stay this long, then drain a
   * `minGapMs` apart.
   */
  endLingerMs: 1500,
} as const;

/** Smoothing of the measured gap between arriving calls. */
const ARRIVAL_SMOOTHING = 0.4;

/**
 * Folds the live part of a conversation on every streamed update, taking
 * members in one at a time: a member due to fold stays as it is until it is
 * admitted, oldest first, at `nextAt` (see `ABSORB_PACING`), so the caller
 * can time and animate each step. While a run is active its recent calls
 * stay full cards; once it ends they are due too, so a finished turn drains
 * into its folds. Folding only moves forward: admitted members stay folded,
 * so a call briefly between its draft and its stored record does not bounce
 * the oldest card back out of its group. A conversation seen for the first
 * time (opened, or opened mid-run) folds at once. So does an update that
 * catches up (a hidden pane or window gets everything it missed at once):
 * when a member is due the moment it first shows, the reader saw none of it,
 * and pacing that backlog would keep the transcript moving for as long as it
 * takes to drain.
 */
export class LiveTranscriptFolder {
  #conversation: string | undefined;
  #fresh = true;
  readonly #folded = new Set<string>();
  /** When each member first showed, to give it its dwell time. */
  readonly #seenAt = new Map<string, number>();
  #lastArrival: number | undefined;
  #arrivalGap: number = ABSORB_PACING.maxGapMs;
  #lastAdmit = Number.NEGATIVE_INFINITY;
  #endedAt: number | undefined;

  fold(
    nodes: readonly TranscriptDisplayNode[],
    conversation: string,
    running: boolean,
    now: number,
  ): LiveFold {
    if (conversation !== this.#conversation) {
      this.#conversation = conversation;
      this.#folded.clear();
      this.#seenAt.clear();
      this.#fresh = true;
      this.#lastArrival = undefined;
      this.#arrivalGap = ABSORB_PACING.maxGapMs;
      this.#lastAdmit = Number.NEGATIVE_INFINITY;
    }
    if (running) this.#endedAt = undefined;
    else this.#endedAt ??= now;
    const arrived = new Set(
      nodes.flatMap((node) => (this.#see(node, now) ? [node.key] : [])),
    );

    let due: string[] = [];
    let unseenDue = false;
    for (const node of foldToolActivity(
      nodes,
      running ? RECENT_TOOL_CALLS : 0,
      this.#folded,
    )) {
      if (node.kind !== "tool_fold") continue;
      for (const item of node.items) {
        if (this.#fresh) this.#folded.add(item.key);
        else if (!this.#folded.has(item.key)) {
          due.push(item.key);
          if (arrived.has(item.key)) unseenDue = true;
        }
      }
    }
    if (unseenDue) {
      for (const key of due) this.#folded.add(key);
      due = [];
    }
    if (nodes.length > 0) this.#fresh = false;
    const next = due[0];
    return {
      nodes: foldRuns(
        nodes,
        (node): node is FoldMember =>
          foldable(node) && this.#folded.has(node.key),
      ),
      next,
      nextAt: next === undefined ? now : this.#nextAt(next, due.length),
    };
  }

  admit(key: string, now: number): void {
    this.#folded.add(key);
    this.#lastAdmit = now;
  }

  /** Records when a node first shows; true when that is now. */
  #see(node: TranscriptDisplayNode, now: number): boolean {
    if (this.#seenAt.has(node.key)) return false;
    this.#seenAt.set(node.key, now);
    if (node.kind !== "tool" || this.#fresh) return true;
    if (this.#lastArrival !== undefined) {
      this.#arrivalGap +=
        ARRIVAL_SMOOTHING * (now - this.#lastArrival - this.#arrivalGap);
    }
    this.#lastArrival = now;
    return true;
  }

  #nextAt(key: string, waiting: number): number {
    const pacing = ABSORB_PACING;
    if (waiting > pacing.burstBacklog) {
      return this.#lastAdmit + pacing.burstGapMs;
    }
    // A finished turn has nothing left arriving: it drains at a steady pace.
    if (this.#endedAt !== undefined) {
      return Math.max(
        this.#endedAt + pacing.endLingerMs,
        this.#lastAdmit + pacing.minGapMs,
      );
    }
    const gap = Math.min(
      pacing.maxGapMs,
      Math.max(pacing.minGapMs, this.#arrivalGap),
    );
    const seenAt = this.#seenAt.get(key) ?? Number.NEGATIVE_INFINITY;
    return Math.max(seenAt + pacing.minDwellMs, this.#lastAdmit + gap);
  }
}

function foldCalls(node: ToolFoldNode): ToolCallTranscriptRecord[] {
  return node.items.flatMap((item) =>
    item.kind === "tool" && item.toolCall ? [item.toolCall] : [],
  );
}

function presentation(call: ToolCallTranscriptRecord) {
  return toolPresentationCached(parseToolViewCached(call), call);
}

/**
 * What the chip says while a member flies into its group: the tool and the
 * last part of its main argument, as its card header shows them.
 */
export function foldChipLabel(member: ToolFoldNode["items"][number]): string {
  if (member.kind !== "tool") return "Thought";
  const call = member.toolCall;
  if (!call) return "tool";
  const { badge, primaryArg } = presentation(call);
  const text = primaryArg?.text.trim().split("\n")[0] ?? "";
  const tail = text.split("/").filter(Boolean).at(-1) ?? text;
  if (!tail) return badge;
  return `${badge} · ${tail.length > 32 ? `${tail.slice(0, 31)}…` : tail}`;
}

/** A call that did not succeed: the card shows it in a warning or error tone. */
export function toolCallFailed(call: ToolCallTranscriptRecord): boolean {
  const tone = presentation(call).dotTone;
  return tone === "destructive" || tone === "warning";
}

export type ToolFoldSummary = {
  tools: number;
  failures: number;
  /** Wall time from the first call's start to the last call's end. */
  durationMs: number;
};

export function summarizeToolFold(node: ToolFoldNode): ToolFoldSummary {
  const calls = foldCalls(node);
  const starts = calls.map((call) =>
    Date.parse(call.startedAt ?? call.createdAt),
  );
  const ends = calls.map((call) =>
    Date.parse(call.settledAt ?? call.updatedAt),
  );
  return {
    tools: calls.length,
    failures: calls.filter(toolCallFailed).length,
    durationMs: calls.length ? Math.max(...ends) - Math.min(...starts) : 0,
  };
}

export type ToolFoldPreview = {
  edited: {
    path: string;
    name: string;
    added: number;
    removed: number;
    created: boolean;
  }[];
  commands: string[];
  /** Counts of the other calls, e.g. "2 reads", "1 search". */
  others: string[];
};

const OTHER_LABELS: Record<string, readonly [string, string]> = {
  read: ["read", "reads"],
  grep: ["search", "searches"],
  find: ["search", "searches"],
  ls: ["listing", "listings"],
};

function argument(call: ToolCallTranscriptRecord, name: string): string {
  const value = (call.argsPreview as Record<string, unknown> | undefined)?.[
    name
  ];
  return typeof value === "string" ? value : "";
}

/** What a fold changed and ran, for its hover preview. */
export function previewToolFold(node: ToolFoldNode): ToolFoldPreview {
  const edited = new Map<string, ToolFoldPreview["edited"][number]>();
  const commands: string[] = [];
  const others = new Map<string, number>();
  for (const call of foldCalls(node)) {
    if (call.toolName === "edit" || call.toolName === "write") {
      const path = argument(call, "path");
      const entry = edited.get(path) ?? {
        path,
        name: path.split("/").at(-1) || path,
        added: 0,
        removed: 0,
        created: false,
      };
      for (const item of presentation(call).meta ?? []) {
        const added = /^\+(\d+)$/.exec(item.text);
        const removed = /^[-−](\d+)$/.exec(item.text);
        if (added) entry.added += Number(added[1]);
        if (removed) entry.removed += Number(removed[1]);
        if (item.text === "created") entry.created = true;
      }
      edited.set(path, entry);
    } else if (call.toolName === "bash") {
      const command = argument(call, "command");
      commands.push(command.split("\n").find((line) => line.trim()) ?? command);
    } else {
      const label = OTHER_LABELS[call.toolName]?.[0] ?? call.toolName;
      others.set(label, (others.get(label) ?? 0) + 1);
    }
  }
  return {
    edited: [...edited.values()],
    commands,
    others: [...others].map(([label, count]) => {
      const plural =
        Object.values(OTHER_LABELS).find(([one]) => one === label)?.[1] ??
        `${label} calls`;
      return `${count} ${count === 1 ? label : plural}`;
    }),
  };
}
