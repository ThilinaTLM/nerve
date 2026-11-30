import type {
  EventTreeNode,
  TransferredConversationEvent,
} from "@nervekit/contracts/core";

/** A prompt cache refresh: recorded on the path for cost only, never shown. */
export function isCacheWarmEvent(event: TransferredConversationEvent): boolean {
  return (
    event.type === "system_event" && event.payload.subtype === "cache_warm"
  );
}

/** The newest event on the path the user can see, skipping trailing cache refreshes. */
export function visibleHeadEventId(
  events: readonly TransferredConversationEvent[],
): string | undefined {
  return events.findLast((event) => !isCacheWarmEvent(event))?.id;
}

/**
 * The daemon's tree already omits cache refreshes; this covers events loaded
 * since. Drops cache refreshes from the tree and links their children to the nearest
 * visible ancestor, so they never become history nodes, folded steps or forks.
 */
export function withoutCacheWarms(
  tree: readonly EventTreeNode[],
  events: readonly TransferredConversationEvent[],
): readonly EventTreeNode[] {
  const hidden = new Set(
    events.filter(isCacheWarmEvent).map((event) => event.id),
  );
  if (!hidden.size) return tree;
  const parentOf = new Map(tree.map((node) => [node.id, node.previousEventId]));
  const visibleParent = (id: string | null) => {
    let cursor = id;
    while (cursor && hidden.has(cursor)) cursor = parentOf.get(cursor) ?? null;
    return cursor;
  };
  return tree.flatMap((node) => {
    if (hidden.has(node.id)) return [];
    const previousEventId = visibleParent(node.previousEventId);
    return previousEventId === node.previousEventId
      ? [node]
      : [{ ...node, previousEventId }];
  });
}
