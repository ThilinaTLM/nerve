import type { Attachment } from "svelte/attachments";
import { paintReadAloud } from "./read-aloud-highlight";
import { speechPlayer } from "./speech-player.svelte";

/**
 * Attach to the element holding a message's or document's rendered Markdown: while
 * the message or document `key` is being read it highlights the sentence (or block) that is
 * audible, and clears it when the reading moves on, stops or this unmounts.
 */
export function readAloudHighlight(
  key: string | undefined,
): Attachment<HTMLElement> {
  return (root) => {
    const highlight = speechPlayer.highlight;
    if (!key || highlight?.key !== key) return;
    return paintReadAloud(root, highlight.segments);
  };
}
