import type { ToolCall } from "@nervekit/contracts/core";

/**
 * Marks a call naming a tool its request did not offer. It lives in the row's
 * supervision, which the response leaves out.
 */
const role = "unadvertised";

export const notOffered = (toolName: string): string =>
  `${toolName}: not available in this conversation`;

export const unadvertisedSupervision = (
  toolName: string,
): NonNullable<ToolCall["supervision"]> => ({
  decision: "deny",
  reason: notOffered(toolName),
  suggestedRules: [],
  authority: { role },
});

export function isUnadvertised(call: ToolCall): boolean {
  const authority = call.supervision?.authority;
  return (
    typeof authority === "object" &&
    authority !== null &&
    "role" in authority &&
    authority.role === role
  );
}
