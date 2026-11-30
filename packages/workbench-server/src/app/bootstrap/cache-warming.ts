import type { ConversationCoreOptions } from "@nervekit/conversation-core";
import type { RuntimeDeps } from "./create-runtime-services.js";

/** Prompt cache warming host; each conversation's mode comes from its agent configuration. */
export function cacheWarmingHost(
  deps: Pick<RuntimeDeps, "logger">,
): ConversationCoreOptions["cacheWarming"] {
  return {
    debug: (message, details) => void deps.logger.debug(message, details),
  };
}
