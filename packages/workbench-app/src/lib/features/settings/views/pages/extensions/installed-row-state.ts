import type { ExtensionCatalogEntry } from "@nervekit/contracts/extensions";
import { installedProblem } from "./extensions-view";

/**
 * What a list row shows for an extension on disk. A declined one has no
 * problem line, only its badge. An extension that is off is muted, except when
 * it has a problem: muting would hide why.
 */
export function installedRowState(entry: ExtensionCatalogEntry): {
  problem: string | undefined;
  muted: boolean;
} {
  const declined =
    entry.state === "pending_consent" && entry.trustState === "declined";
  const problem = declined ? undefined : installedProblem(entry);
  return { problem, muted: entry.state !== "enabled" && !problem };
}
