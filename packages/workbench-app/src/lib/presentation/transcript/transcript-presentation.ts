import type { TimelineItem } from "../state/timeline";

export type TimelineMessageItem = Extract<TimelineItem, { kind: "message" }>;

/** Consecutive assistant thinking messages rendered as one flat reasoning row. */
export type ThinkingGroupNode = {
  kind: "thinking_group";
  key: string;
  items: TimelineMessageItem[];
};

export type ToolActivityNode = Extract<TimelineItem, { kind: "tool" }>;

/**
 * Settled tool calls (and the reasoning between them) folded into one row:
 * a run between two messages, shown as "N tool calls" or, for a single
 * call, as its one-line header. The key is the first member's key, so the
 * row keeps its identity while later calls join it.
 */
export type ToolFoldNode = {
  kind: "tool_fold";
  key: string;
  items: (ToolActivityNode | ThinkingGroupNode)[];
};

export type TranscriptDisplayNode =
  | TimelineItem
  | ThinkingGroupNode
  | ToolFoldNode;

function isThinkingNode(node: TimelineItem): node is TimelineMessageItem {
  return (
    node.kind === "message" &&
    node.item.role === "assistant" &&
    node.item.displayKind === "thinking"
  );
}

/**
 * Collapse consecutive assistant thinking messages into single
 * `thinking_group` nodes so a burst of reasoning renders as one flat row.
 * The group key is the first member's key, keeping row identity stable
 * as later blocks stream in and join the group.
 */
export function groupConsecutiveThinking(
  timeline: readonly TimelineItem[],
): TranscriptDisplayNode[] {
  const result: TranscriptDisplayNode[] = [];
  for (const node of timeline) {
    if (!isThinkingNode(node)) {
      result.push(node);
      continue;
    }
    const previous = result.at(-1);
    if (previous?.kind === "thinking_group") {
      previous.items.push(node);
    } else {
      result.push({ kind: "thinking_group", key: node.key, items: [node] });
    }
  }
  return result;
}

/** The context menu target of a reasoning row: its blocks as one text. */
export function thinkingMenuTarget(group: ThinkingGroupNode) {
  const first = group.items[0]?.item;
  if (!first) return undefined;
  return {
    kind: "thinking" as const,
    item: {
      ...first,
      text: group.items.map((member) => member.item.text).join("\n\n"),
    },
  };
}
