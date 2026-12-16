type LiveSlotBlock = {
  turnId: string;
  contentIndex: number;
  toolCall?: unknown;
  settled?: true;
};

/** Drops a turn's ephemeral assistant/thinking/tool-draft blocks when the
 * provider request restarts; other turns keep their drafts. */
export function resetLiveTurnBlocks<T extends { turnId: string }>(
  blocks: readonly T[],
  turnId: string,
): T[] {
  return blocks.filter((block) => block.turnId !== turnId);
}

/**
 * A turn's live blocks once its assistant message is stored. Text and
 * reasoning give way to the message. A tool-call draft without a tool call
 * record yet stays, marked `settled`, until `dropSettledDraft` removes it:
 * the message and the record reach the client separately, and dropping the
 * draft first left the call without a transcript row for a frame.
 */
export function settleLiveTurnBlocks<T extends LiveSlotBlock>(
  blocks: readonly T[],
  turnId: string,
  hasRecord: (block: T) => boolean,
): T[] {
  return blocks.flatMap((block) => {
    if (block.turnId !== turnId) return [block];
    if (block.toolCall === undefined || hasRecord(block)) return [];
    return [{ ...block, settled: true as const }];
  });
}

/** Drops the settled draft that a tool call record now stands for. */
export function dropSettledDraft<T extends LiveSlotBlock>(
  blocks: readonly T[],
  turnId: string,
  contentIndex: number | null,
): T[] {
  const next = blocks.filter(
    (block) =>
      !(
        block.settled &&
        block.turnId === turnId &&
        block.contentIndex === contentIndex
      ),
  );
  return next.length === blocks.length ? (blocks as T[]) : next;
}
