import type { StatusTone } from "@nervekit/ui-kit/display/status";
import type { CompactionNotice } from "../../state/transcript-types";
import type { CardGlyph } from "../../cards/card-presentation";

export type CompactionNoticeHeader = {
  tone: StatusTone;
  glyph: CardGlyph;
  busy: boolean;
  badge: string;
  /** Absent for checkpoints stored without their trigger. */
  arg?: string;
  statusLabel: string;
};

function reasonLabel(notice: CompactionNotice): string | undefined {
  if (notice.reason === "threshold") return "auto compact";
  if (notice.reason === "overflow") return "overflow recovery";
  if (notice.reason === "manual") return "manual";
  return undefined;
}

export function compactionNoticeHeader(
  notice: CompactionNotice,
): CompactionNoticeHeader {
  const arg = reasonLabel(notice);
  switch (notice.state) {
    case "queued":
      return {
        tone: "neutral",
        glyph: "compaction",
        busy: false,
        badge: "compact_pending",
        arg,
        statusLabel: "Compaction pending",
      };
    case "running":
      return {
        tone: "info",
        glyph: "compaction",
        busy: true,
        badge: "compacting",
        arg,
        statusLabel: notice.stopping
          ? "Stopping compaction"
          : "Compacting the conversation context",
      };
    case "cancelled":
      return {
        tone: "warning",
        glyph: "compaction",
        busy: false,
        badge: "compact_stopped",
        arg,
        statusLabel: "Compaction stopped",
      };
    case "failed":
      return {
        tone: notice.code ? "warning" : "destructive",
        glyph: "bell-dot",
        busy: false,
        badge: "compact_failed",
        arg,
        statusLabel: "Compaction failed",
      };
    default:
      if (
        typeof notice.tokensAfter === "number" &&
        typeof notice.thresholdTokens === "number" &&
        notice.tokensAfter >= notice.thresholdTokens
      ) {
        return {
          tone: "warning",
          glyph: "compaction",
          busy: false,
          badge: "compacted",
          arg,
          statusLabel:
            "Insufficient context reduction: still at or above the compaction threshold",
        };
      }
      return {
        tone: "success",
        glyph: "compaction",
        busy: false,
        badge: "compacted",
        arg,
        statusLabel: "Context compacted",
      };
  }
}
