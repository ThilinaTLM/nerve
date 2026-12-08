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
import {
  ChatGptTranscriptionEngine,
  OPENAI_CODEX_PROVIDER,
} from "../../domains/transcription/chatgpt-transcription-engine.js";
import { DictationClipRecorder } from "../../domains/transcription/dictation-clip-recorder.js";
import { LocalTranscriptionEngine } from "../../domains/transcription/local-transcription-engine.js";
import { nativeTranscription } from "../../domains/transcription/native-transcription.js";
import { TranscriptionService } from "../../domains/transcription/transcription.service.js";
import type { AuthManager } from "../../domains/auth/index.js";
import type { ApplicationLogger } from "../../infrastructure/diagnostics/index.js";
import type { WorkbenchNoticePublisher } from "../../infrastructure/events/index.js";
import type { InitializedStorage } from "../../infrastructure/storage-bootstrap/index.js";
import { version as nerveVersion } from "../version.js";

/** Packs (downloadable models and runtimes) and the on-demand speech and dictation engines built from them. */
export function createVoice(deps: {
  storage: InitializedStorage;
  events: WorkbenchNoticePublisher;
  logger: ApplicationLogger;
  activities: ActivityProducerPort;
  auth: AuthManager;
}): {
  packs: PackService;
  speech: SpeechService;
  transcription: TranscriptionService;
} {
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
  // Stage 1 of the local language model proposal (temporary): with NERVE_DICTATE_CLIPS=1, keep every dictation for the benchmark.
  const clips =
    process.env.NERVE_DICTATE_CLIPS === "1"
      ? new DictationClipRecorder({
          folder: storage.paths.dictateClipsPath,
          nerveVersion,
          warn,
        })
      : undefined;
  const transcription: TranscriptionService = new TranscriptionService({
    settings: () => storage.settings.transcription,
    catalog: packCatalog,
    packStatus: (id) => packs.get(id).status,
    packDirectory: (id) => packs.installedDirectory(id),
    runtimeLibrary: (id) => packs.installedLibrary(id),
    chatGptConnected: async () =>
      (await deps.auth.getCredential(OPENAI_CODEX_PROVIDER))?.type === "oauth",
    createChatGptEngine: (model) =>
      new ChatGptTranscriptionEngine(deps.auth, model),
    createLocalEngine: (resolved) =>
      new LocalTranscriptionEngine(resolved, nativeTranscription),
    onChanged: (status) =>
      events.publishBestEffort("transcription.changed", status),
    nativeAvailable: nativeTranscription.isAvailable,
    joinPath: join,
    ...(clips ? { recordClip: (clip) => void clips.record(clip) } : {}),
    warn,
  });
  // Automatic follows the ChatGPT sign-in, so a change of providers can change what is in effect.
  events.subscribeNotify((event) => {
    if (event.type === "auth.providers_changed") {
      void transcription.reconcile().catch((error) => warn(String(error)));
    }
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
      // Every status change (downloading, failed too) can change readiness; unchanged status is not republished.
      void transcription.reconcile().catch((error) => warn(String(error)));
    },
    beforeRemove: async (id) => {
      const results = await Promise.allSettled([
        speech.releasePack(id),
        transcription.releasePack(id),
      ]);
      for (const result of results) {
        if (result.status === "rejected") throw result.reason;
      }
    },
    warn,
  });
  const packActivities = new PackActivityProducer(deps.activities, packs);
  return { packs, speech, transcription };
}
