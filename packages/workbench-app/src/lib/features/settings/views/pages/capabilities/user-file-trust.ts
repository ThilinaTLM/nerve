import type { TrustState } from "@nervekit/contracts/core";

/**
 * The trust state the user's own `agent.json` is shown with: its review's, and
 * until that arrives, waiting when the attention model lists it. A trusted file
 * needs no notice. (`agentConfiguration.get` reports trust for project files
 * only.)
 */
export function userFileTrust(
  waiting: boolean,
  reviewed: TrustState | undefined,
): TrustState | undefined {
  if (reviewed) return reviewed === "trusted" ? undefined : reviewed;
  return waiting ? "needs_review" : undefined;
}
