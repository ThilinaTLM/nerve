import { join } from "node:path";
import { packCatalog } from "@nervekit/contracts/packs";
import type { ActivityProducerPort } from "../../domains/activity/activity.service.js";
import { PackActivityProducer } from "../../domains/packs/pack-activity-producer.js";
import { PackService } from "../../domains/packs/pack.service.js";
import { LocalKokoroEngine } from "../../domains/speech/local-kokoro-engine.js";
import {
  extractArchiveEntry,
  nativeSpeech,
} from "../../domains/speech/native-speech.js";
import { SpeechService } from "../../domains/speech/speech.service.js";
import type { ApplicationLogger } from "../../infrastructure/diagnostics/index.js";
import type { WorkbenchNoticePublisher } from "../../infrastructure/events/index.js";
import type { InitializedStorage } from "../../infrastructure/storage-bootstrap/index.js";

/** Packs (downloadable models and runtimes) and the on-demand speech engine built from them. */
export function createSpeech(deps: {
  storage: InitializedStorage;
  events: WorkbenchNoticePublisher;
  logger: ApplicationLogger;
  activities: ActivityProducerPort;
}): { packs: PackService; speech: SpeechService } {
  const { storage, events, logger } = deps;
  const warn = (message: string, context?: Record<string, unknown>) =>
    void logger.warn(message, { context });
  const speech: SpeechService = new SpeechService({
    settings: () => storage.settings.speech,
    catalog: packCatalog,
    packDirectory: (id) => packs.installedDirectory(id),
    runtimeLibrary: (id) => packs.installedLibrary(id),
    createEngine: (resolved) => new LocalKokoroEngine(resolved, nativeSpeech),
    onChanged: (status) =>
      events.publishBestEffort("speech.changed", { status }),
    nativeAvailable: nativeSpeech.isAvailable,
    joinPath: join,
    warn,
  });
  const packs: PackService = new PackService({
    packsPath: storage.paths.packsPath,
    catalog: packCatalog,
    platform: `${process.platform}-${process.arch}`,
    extractEntry: extractArchiveEntry,
    onChanged: (pack) => {
      events.publishBestEffort("packs.changed", { pack });
      packActivities.report(pack);
      if (pack.status === "installed" || pack.status === "not_installed") {
        void speech.reconcile().catch((error) => warn(String(error)));
      }
    },
    beforeRemove: (id) => speech.releasePack(id),
    warn,
  });
  const packActivities = new PackActivityProducer(deps.activities, packs);
  return { packs, speech };
}
