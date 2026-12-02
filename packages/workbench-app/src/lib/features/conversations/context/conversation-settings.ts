import {
  autoCompactionSettingsSchema,
  type AutoCompactionSettings,
} from "@nervekit/contracts/settings";
import { tokenLimitText } from "$lib/presentation/settings/compaction-options";
import {
  AGENT_PROFILE_INSTRUCTIONS_MAX_BYTES,
  utf8ByteLength,
} from "@nervekit/contracts/agent-profiles";

const PROFILE_LABELS: Record<AutoCompactionSettings["profile"], string> = {
  aggressive: "Aggressive",
  balanced: "Balanced",
  conservative: "Conservative",
  custom: "Custom",
};

const PROFILE_PERCENTS: Record<
  Exclude<AutoCompactionSettings["profile"], "custom">,
  number
> = { aggressive: 70, balanced: 80, conservative: 90 };

/** One-line description, e.g. `Balanced`, `Custom · 75%` or `Balanced · 400k`. */
export function compactionSummary(settings: AutoCompactionSettings): string {
  if (!settings.auto) return "Off";
  const label = PROFILE_LABELS[settings.profile];
  return [
    label,
    settings.profile === "custom" ? `${settings.customTriggerPercent}%` : "",
    settings.triggerTokenLimit == null
      ? ""
      : `${settings.triggerTokenLimit / 1000}k`,
  ]
    .filter(Boolean)
    .join(" · ");
}

/**
 * Context tokens at which auto-compaction triggers: the percent of the window or
 * the token limit, whichever comes first. Mirrors the harness policy; undefined
 * when auto-compaction is off or the window is unknown.
 */
export function autoCompactionThreshold(
  settings: AutoCompactionSettings | undefined,
  contextWindow: number,
): number | undefined {
  if (!settings?.auto || !(contextWindow > 0)) return undefined;
  const percent =
    settings.profile === "custom"
      ? settings.customTriggerPercent
      : PROFILE_PERCENTS[settings.profile];
  return Math.min(
    Math.floor(contextWindow * (percent / 100)),
    settings.triggerTokenLimit ?? Number.POSITIVE_INFINITY,
  );
}

/** What the effective setting does, e.g. `Compact at 80% and retain about 10,000 recent tokens`. */
export function compactionDetail(settings: AutoCompactionSettings): string {
  if (!settings.auto) return "Auto-compaction is off";
  const percent =
    settings.profile === "custom"
      ? settings.customTriggerPercent
      : PROFILE_PERCENTS[settings.profile];
  const trigger =
    settings.triggerTokenLimit == null
      ? `${percent}%`
      : `${percent}% or ${tokenLimitText(settings.triggerTokenLimit)}, whichever comes first,`;
  return `Compact at ${trigger} and retain about 10,000 recent tokens`;
}

/** First problem with a compaction draft, using the contract's own bounds. */
export function compactionDraftError(
  draft: AutoCompactionSettings,
): string | undefined {
  const result = autoCompactionSettingsSchema.safeParse(draft);
  if (result.success) return undefined;
  const field = result.error.issues[0]?.path[0];
  if (field === "customTriggerPercent")
    return "Compact at must be a whole number from 60 to 90.";
  if (field === "triggerTokenLimit")
    return "Token limit must be a whole number from 20 to 10,000 (thousands).";
  return "Invalid compaction settings.";
}

export function compactionsEqual(
  a: AutoCompactionSettings,
  b: AutoCompactionSettings,
): boolean {
  return (
    a.auto === b.auto &&
    a.profile === b.profile &&
    a.customTriggerPercent === b.customTriggerPercent &&
    (a.triggerTokenLimit ?? null) === (b.triggerTokenLimit ?? null)
  );
}

export const INSTRUCTIONS_MAX_BYTES = AGENT_PROFILE_INSTRUCTIONS_MAX_BYTES;

export function instructionsBytes(text: string): number {
  return utf8ByteLength(text);
}

export function instructionsOverLimit(text: string): boolean {
  return utf8ByteLength(text) > INSTRUCTIONS_MAX_BYTES;
}

export function formatBytes(bytes: number): string {
  return bytes < 1024 ? `${bytes} B` : `${(bytes / 1024).toFixed(1)} KB`;
}

/** Empty or whitespace-only text clears the instructions. */
export function instructionsPatch(text: string): string | null {
  return text.trim() ? text : null;
}
