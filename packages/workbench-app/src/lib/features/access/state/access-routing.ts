import type { AccessSession } from "@nervekit/contracts/access";

export type AccessScreen = "app" | "pair" | "blocked";

/** Which screen an unauthenticated (or authenticated) visitor sees. */
export function resolveAccessScreen(session: AccessSession): AccessScreen {
  if (session.authenticated) return "app";
  return session.pairingAvailable ? "pair" : "blocked";
}
