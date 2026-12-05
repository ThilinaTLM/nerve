import {
  createDebouncedTask,
  sleep,
  type DebounceClock,
} from "@nervekit/primitives";
import type { PackDefinition, PackId } from "@nervekit/contracts/packs";
import type { SpeechSettings, SpeechStatus } from "@nervekit/contracts/speech";
import { ApplicationError } from "../../core/application-error.js";
import type {
  ResolvedLocalEngine,
  SpeechChunk,
  SpeechEngine,
} from "./speech-engine.js";

export const SPEECH_IDLE_UNLOAD_MS = 5 * 60 * 1000;
/** How long a new reading waits for the one it replaces to stop. */
const TAKE_OVER_TIMEOUT_MS = 5_000;

export interface SpeechServiceDeps {
  settings(): SpeechSettings;
  catalog: readonly PackDefinition[];
  /** Absolute folder of an installed pack, undefined when not installed. */
  packDirectory(id: PackId): string | undefined;
  /** Absolute path of an installed runtime pack's shared library, undefined when not installed. */
  runtimeLibrary(id: PackId): string | undefined;
  createEngine(resolved: ResolvedLocalEngine): SpeechEngine;
  onChanged(status: SpeechStatus): void;
  /** Whether the native speech domain can run on this machine. */
  nativeAvailable?(): boolean;
  clock?: DebounceClock;
  idleUnloadMs?: number;
  joinPath(directory: string, relative: string): string;
  warn?(message: string, context?: Record<string, unknown>): void;
}

export interface SpeechSession {
  sampleRate: number;
  /** Chunks as synthesized; ends the session (releases the busy lock) when finished or abandoned. */
  chunks(): AsyncIterable<SpeechChunk>;
  /** Releases the busy lock; safe to call more than once. */
  close(): void;
}

type EngineState = "not_loaded" | "loading" | "ready" | "failed";

/** Owns the local speech engine lifecycle: load on demand, one synthesis at a time, idle unload. */
export class SpeechService {
  readonly #deps: SpeechServiceDeps;
  readonly #idle;
  #engine: { packId: string; engine: SpeechEngine } | undefined;
  #state: EngineState = "not_loaded";
  #failure: string | undefined;
  #session: { controller: AbortController; done: Promise<void> } | undefined;
  /** The model load in progress, owned by the service (see `#ensureLoaded`). */
  #loading:
    | {
        packId: string;
        controller: AbortController;
        promise: Promise<SpeechEngine>;
      }
    | undefined;
  #lastPublished: string | undefined;

  constructor(deps: SpeechServiceDeps) {
    this.#deps = deps;
    this.#idle = createDebouncedTask(
      () => void this.unload().catch((error) => this.#warn(error)),
      deps.idleUnloadMs ?? SPEECH_IDLE_UNLOAD_MS,
      deps.clock,
    );
  }

  status(): SpeechStatus {
    const resolved = this.#resolve();
    if ("unavailable" in resolved) {
      return {
        state: "unavailable",
        ...(resolved.packId ? { packId: resolved.packId } : {}),
        reason: resolved.unavailable,
      };
    }
    const packId = resolved.engine.packId;
    if (this.#engine && this.#engine.packId !== packId) {
      return { state: "not_loaded", packId };
    }
    return {
      state: this.#state,
      packId,
      ...(this.#state === "failed" && this.#failure
        ? { reason: this.#failure }
        : {}),
    };
  }

  /** Validates the request, loads the engine if needed and takes the busy lock. */
  async open(request: {
    text: string;
    voice?: string;
    speed?: number;
    signal?: AbortSignal;
  }): Promise<SpeechSession> {
    const settings = this.#deps.settings();
    if (!settings.enabled) {
      throw new ApplicationError(
        409,
        "SPEECH_DISABLED",
        "Read aloud is turned off. Turn it on in Settings › App › Read aloud.",
      );
    }
    const resolved = this.#resolve();
    if ("unavailable" in resolved) {
      throw new ApplicationError(
        409,
        "SPEECH_UNAVAILABLE",
        resolved.unavailable,
      );
    }
    request.signal?.throwIfAborted();
    const local = resolved.engine;
    // Claim the lock before the first await so concurrent opens queue behind
    // each other: the newest wins, and each waits for its predecessor.
    const previous = this.#session;
    const controller = new AbortController();
    let release!: () => void;
    const released = new Promise<void>((resolve) => (release = resolve));
    const session = {
      controller,
      // Done once the predecessor is done too, so a superseded waiter never
      // lets its successor overlap the reading before it.
      done: Promise.all([previous?.done, released]).then(() => undefined),
    };
    this.#session = session;
    this.#idle.cancel();
    previous?.controller.abort();
    let closed = false;
    const close = () => {
      if (closed) return;
      closed = true;
      request.signal?.removeEventListener("abort", onAbort);
      controller.abort();
      if (this.#session === session) this.#session = undefined;
      release();
      if (this.#engine && this.#state === "ready" && !this.#session) {
        this.#idle.schedule();
      }
    };
    // A session stopped before its chunks are read has nothing to wait for.
    let streaming = false;
    controller.signal.addEventListener(
      "abort",
      () => {
        if (!streaming) close();
      },
      { once: true },
    );
    const onAbort = () => controller.abort();
    request.signal?.addEventListener("abort", onAbort, { once: true });
    if (request.signal?.aborted) controller.abort();

    try {
      if (previous) {
        await this.#waitFor(previous, request.signal, controller, () => {
          // The replaced reading is still running: it stays the one to wait for.
          if (this.#session === session) this.#session = previous;
        });
      }
      const engine = await this.#ensureLoaded(local, controller.signal);
      // Replaced while the engine was being checked: answer as cancelled, not with a session.
      controller.signal.throwIfAborted();
      const voice = local.voices.includes(request.voice ?? settings.voice ?? "")
        ? (request.voice ?? settings.voice)!
        : local.defaultVoice;
      const speed = request.speed ?? settings.speed;
      return {
        sampleRate: local.sampleRate,
        close,
        chunks: () => ({
          async *[Symbol.asyncIterator]() {
            streaming = true;
            try {
              yield* engine.synthesize(request.text, {
                voice,
                speed,
                signal: controller.signal,
              });
            } finally {
              close();
            }
          },
        }),
      };
    } catch (error) {
      close();
      throw error;
    }
  }

  /** Waits for the reading this request replaces to stop its sentence in progress. */
  async #waitFor(
    previous: { done: Promise<void> },
    signal: AbortSignal | undefined,
    own: AbortController,
    stillRunning: () => void,
  ): Promise<void> {
    const waiting = new AbortController();
    const stopped = await Promise.race([
      previous.done.then(() => true),
      sleep(
        TAKE_OVER_TIMEOUT_MS,
        AbortSignal.any([waiting.signal, own.signal]),
      ).then(
        () => false,
        () => false,
      ),
    ]);
    waiting.abort();
    signal?.throwIfAborted();
    if (!stopped) {
      stillRunning();
      throw new ApplicationError(
        429,
        "SPEECH_BUSY",
        own.signal.aborted
          ? "A newer reading replaced this one."
          : "Another reading is in progress.",
        { retryable: true },
      );
    }
  }

  /** Drops the loaded model (waits for a running reading to stop first). */
  async unload(): Promise<SpeechStatus> {
    this.#idle.cancel();
    const loading = this.#loading;
    loading?.controller.abort();
    await loading?.promise.catch(() => undefined);
    const session = this.#session;
    session?.controller.abort();
    await session?.done;
    const loaded = this.#engine;
    this.#engine = undefined;
    this.#state = "not_loaded";
    this.#failure = undefined;
    await loaded?.engine.unload();
    return this.#publish();
  }

  /** Re-reads settings and packs: unloads when read aloud is off or the engine pack changed or went away. */
  async reconcile(): Promise<void> {
    const resolved = this.#resolve();
    const stale =
      this.#engine &&
      ("unavailable" in resolved ||
        resolved.engine.packId !== this.#engine.packId);
    if (stale) await this.unload();
    else if ("unavailable" in resolved && this.#state === "failed") {
      this.#state = "not_loaded";
      this.#failure = undefined;
    }
    this.#publish();
  }

  /** Unloads the engine when it runs from `packId` (the model pack or a pack it requires), before files are deleted. */
  async releasePack(packId: PackId): Promise<void> {
    const loaded = this.#engine;
    if (!loaded) return;
    const pack = this.#deps.catalog.find((c) => c.id === loaded.packId);
    if (loaded.packId === packId || pack?.requires.includes(packId)) {
      await this.unload();
    }
  }

  async dispose(): Promise<void> {
    await this.unload();
  }

  /**
   * The loaded engine for `local`. The load belongs to the service, not to the
   * request that started it: a request that is cancelled only stops waiting,
   * so a request replacing it during the first load shares that load.
   */
  async #ensureLoaded(
    local: ResolvedLocalEngine,
    signal: AbortSignal,
  ): Promise<SpeechEngine> {
    signal.throwIfAborted();
    if (this.#engine?.packId === local.packId && this.#state === "ready") {
      return this.#engine.engine;
    }
    if (this.#loading?.packId !== local.packId) this.#startLoad(local);
    const loading = this.#loading!.promise;
    return await new Promise<SpeechEngine>((resolve, reject) => {
      const onAbort = () => reject(signal.reason);
      signal.addEventListener("abort", onAbort, { once: true });
      loading
        .then(resolve, reject)
        .finally(() => signal.removeEventListener("abort", onAbort));
    });
  }

  #startLoad(local: ResolvedLocalEngine): void {
    const controller = new AbortController();
    const entry = {
      packId: local.packId,
      controller,
      promise: this.#load(local, controller.signal),
    };
    this.#loading = entry;
    // Nobody may be waiting any more (all requests cancelled); never unhandled.
    entry.promise
      .catch(() => undefined)
      .finally(() => {
        if (this.#loading === entry) this.#loading = undefined;
        if (this.#state === "ready" && !this.#session) this.#idle.schedule();
      });
  }

  async #load(
    local: ResolvedLocalEngine,
    signal: AbortSignal,
  ): Promise<SpeechEngine> {
    if (this.#engine && this.#engine.packId !== local.packId) {
      const old = this.#engine;
      this.#engine = undefined;
      await old.engine.unload();
    }
    const engine = this.#engine?.engine ?? this.#deps.createEngine(local);
    this.#engine = { packId: local.packId, engine };
    this.#state = "loading";
    this.#failure = undefined;
    this.#publish();
    try {
      await engine.load(signal);
      signal.throwIfAborted();
    } catch (error) {
      if (this.#engine?.engine === engine) this.#engine = undefined;
      await engine.unload().catch(() => undefined);
      if (signal.aborted) {
        this.#state = "not_loaded";
        this.#publish();
        throw error;
      }
      const message = error instanceof Error ? error.message : String(error);
      this.#state = "failed";
      this.#failure = `The speech model could not be loaded: ${message}`;
      this.#warn(error);
      this.#publish();
      throw new ApplicationError(
        503,
        "SPEECH_UNAVAILABLE",
        `${this.#failure} Check the model in Settings › App › Read aloud.`,
      );
    }
    this.#state = "ready";
    this.#publish();
    return engine;
  }

  #resolve():
    | { engine: ResolvedLocalEngine }
    | { unavailable: string; packId?: string } {
    const settings = this.#deps.settings();
    if (!settings.enabled) return { unavailable: "Read aloud is turned off." };
    if (this.#deps.nativeAvailable && !this.#deps.nativeAvailable()) {
      return { unavailable: "Read aloud is not supported on this machine." };
    }
    const selection = settings.engine;
    if (!selection) return { unavailable: "No speech model is selected." };
    const packId = selection.pack;
    const pack = this.#deps.catalog.find(
      (candidate) => candidate.id === packId,
    );
    if (!pack?.speech) {
      return { unavailable: `Unknown speech model: ${packId}.`, packId };
    }
    const directory = this.#deps.packDirectory(pack.id);
    if (!directory) {
      return { unavailable: "The speech model is not downloaded.", packId };
    }
    let runtimeLibraryPath: string | undefined;
    for (const requiredId of pack.requires) {
      const required = this.#deps.catalog.find((c) => c.id === requiredId);
      if (required?.kind !== "runtime") continue;
      runtimeLibraryPath = this.#deps.runtimeLibrary(requiredId);
      if (!runtimeLibraryPath) {
        return {
          unavailable: "The speech runtime is not downloaded.",
          packId,
        };
      }
    }
    if (!runtimeLibraryPath) {
      return { unavailable: "The speech model has no runtime.", packId };
    }
    return {
      engine: {
        packId,
        sampleRate: pack.speech.sampleRate,
        voices: pack.speech.voices.map((voice) => voice.id),
        defaultVoice: pack.speech.defaultVoice,
        runtimeLibraryPath,
        modelPath: this.#deps.joinPath(directory, pack.speech.model),
        voicesDir: this.#deps.joinPath(directory, pack.speech.voicesDir),
      },
    };
  }

  #publish(): SpeechStatus {
    const status = this.status();
    const key = JSON.stringify(status);
    if (key !== this.#lastPublished) {
      this.#lastPublished = key;
      this.#deps.onChanged(status);
    }
    return status;
  }

  #warn(error: unknown): void {
    this.#deps.warn?.("Speech engine error", {
      error: error instanceof Error ? error.message : String(error),
    });
  }
}
