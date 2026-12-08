import { SerialQueue, type DebounceClock } from "@nervekit/primitives";
import type {
  PackDefinition,
  PackId,
  PackInstallStatus,
} from "@nervekit/contracts/packs";
import type {
  TranscriptionModel,
  TranscriptionModelSelection,
  TranscriptionSettings,
} from "@nervekit/contracts/settings";
import {
  TRANSCRIPTION_BEST_CHATGPT_MODEL,
  TRANSCRIPTION_BEST_LOCAL_PACK,
  TRANSCRIPTION_ERROR_CODES,
  TRANSCRIPTION_FALLBACK_LOCAL_PACK,
  type AudioTranscriptionResponse,
  type DictationNotReadyReason,
  type DictationState,
  type TranscriptionEngineStatus,
  type TranscriptionStatus,
} from "@nervekit/contracts/transcription";
import { ApplicationError } from "../../core/application-error.js";
import {
  ENGINE_IDLE_UNLOAD_MS,
  OnDemandEngine,
} from "../voice/on-demand-engine.js";
import { validateAudioUpload, type AudioUpload } from "./audio-input.js";
import type { DictationClip } from "./dictation-clip-recorder.js";
import type {
  LocalTranscriptionEngine,
  ResolvedLocalTranscription,
} from "./local-transcription-engine.js";
import type {
  TranscriptionAudio,
  TranscriptionEngine,
  TranscriptionResult,
} from "./transcription-engine.js";

export interface TranscriptionServiceDeps {
  settings(): TranscriptionSettings;
  catalog: readonly PackDefinition[];
  /** Install status of a catalog pack on this machine. */
  packStatus(id: PackId): PackInstallStatus;
  /** Absolute folder of an installed pack, undefined when not installed. */
  packDirectory(id: PackId): string | undefined;
  /** Absolute path of an installed runtime pack's shared library, undefined when not installed. */
  runtimeLibrary(id: PackId): string | undefined;
  /** Whether a ChatGPT account is signed in. */
  chatGptConnected(): Promise<boolean>;
  createChatGptEngine(model: TranscriptionModel): TranscriptionEngine;
  createLocalEngine(
    resolved: ResolvedLocalTranscription,
  ): LocalTranscriptionEngine;
  onChanged(status: TranscriptionStatus): void;
  /** Whether the native transcription domain can run on this machine. */
  nativeAvailable?(): boolean;
  clock?: DebounceClock;
  idleUnloadMs?: number;
  joinPath(directory: string, relative: string): string;
  /** Stage 1 clip collection (temporary, opt-in): called after each transcription settles; must not throw. */
  recordClip?(clip: DictationClip): void;
  warn?(message: string, context?: Record<string, unknown>): void;
}

export const TRANSCRIPTION_IDLE_UNLOAD_MS = ENGINE_IDLE_UNLOAD_MS;

const NOT_READY_MESSAGES: Record<DictationNotReadyReason, string> = {
  off: "Dictation is turned off. Turn it on in Settings › App › Dictation.",
  chatgpt_not_connected:
    "Connect ChatGPT in Settings › Providers to dictate with this model, or pick a model on this computer in Settings › App › Dictation.",
  model_not_installed:
    "The dictation model is not downloaded. Download it in Settings › App › Dictation.",
  model_downloading: "The dictation model is still downloading.",
  unsupported_platform:
    "Local dictation is not supported on this computer. Pick a ChatGPT model in Settings › App › Dictation.",
};

/**
 * Dictation: resolves the model in effect (the setting, or Automatic), reports
 * whether dictation is ready, and transcribes one clip at a time. Local models
 * load on demand and unload when idle (see `OnDemandEngine`); a second clip
 * while one runs is rejected as busy so clients retry.
 */
export class TranscriptionService {
  readonly #deps: TranscriptionServiceDeps;
  readonly #lifecycle: OnDemandEngine<
    LocalTranscriptionEngine,
    ResolvedLocalTranscription
  >;
  readonly #publishing = new SerialQueue();
  #running: { controller: AbortController; done: Promise<void> } | undefined;
  #lastPublished: string | undefined;

  constructor(deps: TranscriptionServiceDeps) {
    this.#deps = deps;
    this.#lifecycle = new OnDemandEngine({
      catalog: deps.catalog,
      create: (resolved) => deps.createLocalEngine(resolved),
      isActive: () => this.#running !== undefined,
      stopActive: async () => {
        const running = this.#running;
        running?.controller.abort();
        await running?.done;
      },
      loadFailed: (message) =>
        new ApplicationError(
          503,
          TRANSCRIPTION_ERROR_CODES.engineFailed,
          `The dictation model could not be loaded: ${message} Check the model in Settings › App › Dictation.`,
        ),
      onChanged: () => void this.#publish().catch((error) => this.#warn(error)),
      warn: (error) => this.#warn(error),
      clock: deps.clock,
      idleUnloadMs: deps.idleUnloadMs,
    });
  }

  async status(): Promise<TranscriptionStatus> {
    const connected = await this.#deps.chatGptConnected();
    return this.#status(connected);
  }

  async dictation(): Promise<DictationState> {
    return (await this.status()).dictation;
  }

  /** Transcribes one uploaded clip with the model in effect. */
  async transcribe(
    upload: AudioUpload,
    options: { signal?: AbortSignal } = {},
  ): Promise<AudioTranscriptionResponse> {
    const { signal } = options;
    signal?.throwIfAborted();
    const audio = validateAudioUpload(upload);
    const settings = this.#deps.settings();
    if (!settings.enabled) {
      throw new ApplicationError(
        409,
        TRANSCRIPTION_ERROR_CODES.disabled,
        NOT_READY_MESSAGES.off,
      );
    }
    const connected = await this.#deps.chatGptConnected();
    signal?.throwIfAborted();
    const dictation = this.#dictation(settings, connected);
    if (!dictation.ready) {
      throw new ApplicationError(
        409,
        TRANSCRIPTION_ERROR_CODES.notReady,
        NOT_READY_MESSAGES[dictation.reason],
        { details: { reason: dictation.reason } },
      );
    }
    const context = {
      languages: settings.languages,
      vocabulary: settings.vocabulary,
      signal,
    };
    const model = dictation.model;
    if (model.provider === "chatgpt") {
      return await this.#recorded(audio, settings, model, signal, () =>
        this.#deps.createChatGptEngine(model.id).transcribe(audio, context),
      );
    }
    const local = this.#resolveLocal(model.pack);
    if (!local) {
      throw new ApplicationError(
        409,
        TRANSCRIPTION_ERROR_CODES.notReady,
        NOT_READY_MESSAGES.model_not_installed,
        { details: { reason: "model_not_installed" } },
      );
    }
    if (this.#running) {
      throw new ApplicationError(
        429,
        TRANSCRIPTION_ERROR_CODES.busy,
        "Another recording is being transcribed.",
        { retryable: true },
      );
    }
    const controller = new AbortController();
    let release!: () => void;
    const done = new Promise<void>((resolve) => (release = resolve));
    this.#running = { controller, done };
    this.#lifecycle.cancelIdle();
    const onAbort = () => controller.abort(signal?.reason);
    signal?.addEventListener("abort", onAbort, { once: true });
    try {
      const engine = await this.#lifecycle.ensureLoaded(
        local,
        controller.signal,
      );
      controller.signal.throwIfAborted();
      return await this.#recorded(
        audio,
        settings,
        model,
        controller.signal,
        () =>
          engine.transcribe(audio, { ...context, signal: controller.signal }),
      );
    } finally {
      signal?.removeEventListener("abort", onAbort);
      this.#running = undefined;
      release();
      this.#lifecycle.scheduleIdle();
    }
  }

  /**
   * Runs the engine call and hands the clip and its outcome to `recordClip`
   * after the response settles. Cancelled requests are not recorded.
   */
  async #recorded(
    audio: TranscriptionAudio,
    settings: TranscriptionSettings,
    model: TranscriptionModelSelection,
    signal: AbortSignal | undefined,
    run: () => Promise<TranscriptionResult>,
  ): Promise<AudioTranscriptionResponse> {
    const createdAt = new Date();
    let result: TranscriptionResult | undefined;
    let error: string | null = null;
    try {
      result = await run();
      return { text: result.text };
    } catch (caught) {
      error = caught instanceof ApplicationError ? caught.code : "ENGINE_ERROR";
      throw caught;
    } finally {
      const record = this.#deps.recordClip;
      const aborted = error !== null && signal?.aborted === true;
      if (record && !aborted) {
        const clip: DictationClip = {
          createdAt,
          audio: audio.data,
          extension: audio.format.extension,
          durationMs: audio.durationMs,
          provider: model.provider,
          model: model.provider === "chatgpt" ? model.id : model.pack,
          packVersion:
            model.provider === "local"
              ? (this.#find(model.pack)?.version ?? null)
              : null,
          rawText: result ? (result.rawText ?? result.text) : null,
          text: result?.text ?? null,
          vocabularyTerms: settings.vocabulary.length,
          languages: settings.languages,
          error,
        };
        setImmediate(() => {
          try {
            record(clip);
          } catch (caught) {
            this.#warn(caught);
          }
        });
      }
    }
  }

  /** Drops the loaded local model (waits for a running clip to stop first). */
  async unload(): Promise<TranscriptionStatus> {
    await this.#lifecycle.unload();
    return await this.#publish();
  }

  /** Re-reads settings, packs and the ChatGPT sign-in: unloads a local model that is no longer in effect. */
  async reconcile(): Promise<void> {
    const connected = await this.#deps.chatGptConnected();
    const { dictation } = this.#status(connected);
    await this.#lifecycle.reconcile(
      dictation.ready && dictation.model.provider === "local"
        ? dictation.model.pack
        : undefined,
    );
    await this.#publish();
  }

  /** Unloads the engine when it runs from `packId` (the model pack or a pack it requires), before files are deleted. */
  async releasePack(packId: PackId): Promise<void> {
    await this.#lifecycle.releasePack(packId);
  }

  async dispose(): Promise<void> {
    await this.#lifecycle.unload();
  }

  #status(connected: boolean): TranscriptionStatus {
    const dictation = this.#dictation(this.#deps.settings(), connected);
    const model = dictation.model;
    if (model.provider === "chatgpt") {
      return { dictation, engine: { state: "idle" } };
    }
    const { state, failure } = this.#lifecycle.stateFor(model.pack);
    const engine: TranscriptionEngineStatus = {
      state: state === "not_loaded" ? "idle" : state,
      packId: model.pack,
      ...(failure
        ? { reason: `The dictation model could not be loaded: ${failure}` }
        : {}),
    };
    return { dictation, engine };
  }

  #dictation(
    settings: TranscriptionSettings,
    connected: boolean,
  ): DictationState {
    const model = settings.model ?? this.#automaticModel(connected);
    const fail = (reason: DictationNotReadyReason): DictationState => ({
      ready: false,
      reason,
      model,
    });
    if (!settings.enabled) return fail("off");
    if (model.provider === "chatgpt") {
      return connected ? { ready: true, model } : fail("chatgpt_not_connected");
    }
    // A saved id that is not a transcription model has nothing to install.
    if (!this.#find(model.pack)?.transcription)
      return fail("model_not_installed");
    if (!this.#supported(model.pack)) return fail("unsupported_platform");
    const plan = [model.pack, ...this.#required(model.pack)];
    if (plan.some((id) => this.#deps.packStatus(id) === "downloading")) {
      return fail("model_downloading");
    }
    if (plan.every((id) => this.#deps.packStatus(id) === "installed")) {
      return { ready: true, model };
    }
    return fail("model_not_installed");
  }

  /**
   * What Automatic uses now: the best ChatGPT model when signed in, else the
   * best installed local model, else the best local model offered here.
   */
  #automaticModel(connected: boolean): TranscriptionModelSelection {
    if (connected) {
      return { provider: "chatgpt", id: TRANSCRIPTION_BEST_CHATGPT_MODEL };
    }
    const candidates = [
      TRANSCRIPTION_BEST_LOCAL_PACK,
      TRANSCRIPTION_FALLBACK_LOCAL_PACK,
    ].filter((id) => this.#supported(id));
    const installed = candidates.find(
      (id) => this.#deps.packStatus(id) === "installed",
    );
    return {
      provider: "local",
      pack: installed ?? candidates[0] ?? TRANSCRIPTION_FALLBACK_LOCAL_PACK,
    };
  }

  /** Whether the model pack is in the catalog, has a build for this machine, and its runtime does too. */
  #supported(packId: PackId): boolean {
    if (this.#deps.nativeAvailable && !this.#deps.nativeAvailable()) {
      return false;
    }
    if (!this.#find(packId)?.transcription) return false;
    return [packId, ...this.#required(packId)].every(
      (id) => this.#deps.packStatus(id) !== "unsupported",
    );
  }

  #find(id: PackId): PackDefinition | undefined {
    return this.#deps.catalog.find((pack) => pack.id === id);
  }

  #required(packId: PackId): PackId[] {
    return [...(this.#find(packId)?.requires ?? [])];
  }

  #resolveLocal(packId: PackId): ResolvedLocalTranscription | undefined {
    const pack = this.#find(packId);
    const files = pack?.transcription?.files;
    const directory = this.#deps.packDirectory(packId);
    if (!pack || !files || !directory) return undefined;
    let runtimeLibraryPath: string | undefined;
    for (const requiredId of pack.requires) {
      if (this.#find(requiredId)?.kind !== "runtime") continue;
      runtimeLibraryPath = this.#deps.runtimeLibrary(requiredId);
      if (!runtimeLibraryPath) return undefined;
    }
    if (!runtimeLibraryPath) return undefined;
    const path = (relative: string) => this.#deps.joinPath(directory, relative);
    return {
      packId,
      runtimeLibraryPath,
      encoderPath: path(files.encoder),
      decoderJointPath: path(files.decoderJoint),
      preprocessorPath: path(files.preprocessor),
      vocabPath: path(files.vocab),
    };
  }

  /** Publishes the status when it changed; publications keep their order. */
  #publish(): Promise<TranscriptionStatus> {
    return this.#publishing.run(async () => {
      const status = await this.status();
      const key = JSON.stringify(status);
      if (key !== this.#lastPublished) {
        this.#lastPublished = key;
        this.#deps.onChanged(status);
      }
      return status;
    });
  }

  #warn(error: unknown): void {
    this.#deps.warn?.("Transcription engine error", {
      error: error instanceof Error ? error.message : String(error),
    });
  }
}
