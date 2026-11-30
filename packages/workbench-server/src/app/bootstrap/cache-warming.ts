import type { ConversationCoreOptions } from "@nervekit/conversation-core";
import { effectiveCacheWarmingMode } from "@nervekit/contracts/settings";
import type { RuntimeDeps } from "./create-runtime-services.js";

/** Prompt cache warming follows the home setting live; stops are logged at debug level. */
export function cacheWarmingHost(
  deps: Pick<RuntimeDeps, "storage" | "logger">,
): ConversationCoreOptions["cacheWarming"] {
  return {
    mode: () => effectiveCacheWarmingMode(deps.storage.settings.cacheWarming),
    debug: (message, details) => void deps.logger.debug(message, details),
  };
}
