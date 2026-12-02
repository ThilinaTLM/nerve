import {
  COMPACTION_TRIGGER_TOKEN_LIMIT_MAX,
  COMPACTION_TRIGGER_TOKEN_LIMIT_MIN,
} from "@nervekit/contracts/settings";
import type { SettingsChoice } from "./settings-component-contracts";

/** The token limit is edited in thousands of tokens. */
export const TOKEN_LIMIT_INPUT_MIN = COMPACTION_TRIGGER_TOKEN_LIMIT_MIN / 1000;
export const TOKEN_LIMIT_INPUT_MAX = COMPACTION_TRIGGER_TOKEN_LIMIT_MAX / 1000;

/** `400k tokens`, or `No limit`. */
export function tokenLimitText(limit: number | null | undefined): string {
  return limit == null ? "No limit" : `${limit / 1000}k tokens`;
}

/** The input's value in thousands; empty means no limit. */
export function tokenLimitInput(limit: number | null | undefined): string {
  return limit == null ? "" : String(limit / 1000);
}

/** Tokens from an input in thousands: empty is `null` (no limit), anything out of range `undefined`. */
export function parseTokenLimitInput(value: string): number | null | undefined {
  if (!value.trim()) return null;
  const thousands = Number(value);
  return Number.isInteger(thousands) &&
    thousands >= TOKEN_LIMIT_INPUT_MIN &&
    thousands <= TOKEN_LIMIT_INPUT_MAX
    ? thousands * 1000
    : undefined;
}

export const compactionProfileItems: SettingsChoice[] = [
  {
    value: "aggressive",
    label: "Aggressive",
    detail: "Compact at 70% and retain about 10,000 recent tokens",
  },
  {
    value: "balanced",
    label: "Balanced",
    detail: "Compact at 80% and retain about 10,000 recent tokens",
  },
  {
    value: "conservative",
    label: "Conservative",
    detail: "Compact at 90% and retain about 10,000 recent tokens",
  },
  {
    value: "custom",
    label: "Custom",
    detail: "Choose the trigger; retains about 10,000 recent tokens",
  },
];
