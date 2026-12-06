import { createDebouncedTask, type DebounceClock } from "@nervekit/primitives";
import type { PackDefinition, PackId } from "@nervekit/contracts/packs";

export const ENGINE_IDLE_UNLOAD_MS = 5 * 60 * 1000;

export type EngineState = "not_loaded" | "loading" | "ready" | "failed";

/** A local model engine the lifecycle can load and free. */
export interface LoadableEngine {
  /** Loads the model; idempotent. */
  load(signal?: AbortSignal): Promise<void>;
  /** Frees the model; a later `load` starts again. */
  unload(): Promise<void>;
}

export interface OnDemandEngineOptions<
  E extends LoadableEngine,
  R extends { packId: string },
> {
  catalog: readonly PackDefinition[];
  create(resolved: R): E;
  /** Whether work (a reading, a transcription) is running; the idle timer waits for it. */
  isActive(): boolean;
  /** Aborts the running work and resolves once it has stopped. */
  stopActive(): Promise<void>;
  /** The error a request gets when the model could not be loaded. */
  loadFailed(message: string): Error;
  /** The state or failure changed; the owner publishes its status. */
  onChanged(): void;
  warn(error: unknown): void;
  clock?: DebounceClock;
  idleUnloadMs?: number;
}

/**
 * The on-demand lifecycle shared by the local speech and transcription
 * engines: the model loads when the first request needs it, is shared by
 * concurrent requests, unloads after an idle period, and is dropped when its
 * pack, its setting or the machine's support goes away. What a request does
 * with the loaded engine, and how overlapping requests are treated, belongs to
 * the owning service.
 */
export class OnDemandEngine<
  E extends LoadableEngine,
  R extends { packId: string },
> {
  readonly #options: OnDemandEngineOptions<E, R>;
  readonly #idle;
  #engine: { packId: string; engine: E } | undefined;
  #state: EngineState = "not_loaded";
  #failure: string | undefined;
  /** The model load in progress, owned by this object, not by the request that started it. */
  #loading:
    | { packId: string; controller: AbortController; promise: Promise<E> }
    | undefined;

  constructor(options: OnDemandEngineOptions<E, R>) {
    this.#options = options;
    this.#idle = createDebouncedTask(
      () => void this.unload().catch((error) => options.warn(error)),
      options.idleUnloadMs ?? ENGINE_IDLE_UNLOAD_MS,
      options.clock,
    );
  }

  /** The state of the engine for `packId`: not loaded when another pack's engine is held. */
  stateFor(packId: string): { state: EngineState; failure?: string } {
    if (this.#engine && this.#engine.packId !== packId) {
      return { state: "not_loaded" };
    }
    return {
      state: this.#state,
      ...(this.#state === "failed" && this.#failure
        ? { failure: this.#failure }
        : {}),
    };
  }

  get loaded(): boolean {
    return this.#engine !== undefined;
  }

  /** Call when work starts: the model stays loaded while it runs. */
  cancelIdle(): void {
    this.#idle.cancel();
  }

  /** Call when work ends: the model unloads after the idle period. */
  scheduleIdle(): void {
    if (this.#engine && this.#state === "ready" && !this.#options.isActive()) {
      this.#idle.schedule();
    }
  }

  /**
   * The loaded engine for `resolved`. A request that is cancelled only stops
   * waiting, so a request replacing it during the first load shares that load.
   */
  async ensureLoaded(resolved: R, signal: AbortSignal): Promise<E> {
    signal.throwIfAborted();
    if (this.#engine?.packId === resolved.packId && this.#state === "ready") {
      return this.#engine.engine;
    }
    if (this.#loading?.packId !== resolved.packId) this.#startLoad(resolved);
    const loading = this.#loading!.promise;
    return await new Promise<E>((resolve, reject) => {
      const onAbort = () => reject(signal.reason);
      signal.addEventListener("abort", onAbort, { once: true });
      loading
        .then(resolve, reject)
        .finally(() => signal.removeEventListener("abort", onAbort));
    });
  }

  /** Drops the loaded model (waits for running work to stop first). */
  async unload(): Promise<void> {
    this.#idle.cancel();
    const loading = this.#loading;
    loading?.controller.abort();
    await loading?.promise.catch(() => undefined);
    await this.#options.stopActive();
    const loaded = this.#engine;
    this.#engine = undefined;
    this.#state = "not_loaded";
    this.#failure = undefined;
    await loaded?.engine.unload();
    this.#options.onChanged();
  }

  /**
   * Re-reads what the owner wants: `wantedPackId` is the pack the engine
   * should run from, undefined when it is off or unavailable. Unloads a
   * stale engine and clears a failure nothing can retry.
   */
  async reconcile(wantedPackId: string | undefined): Promise<void> {
    const stale =
      this.#engine &&
      (wantedPackId === undefined || wantedPackId !== this.#engine.packId);
    if (stale) {
      await this.unload();
      return;
    }
    if (wantedPackId === undefined && this.#state === "failed") {
      this.#state = "not_loaded";
      this.#failure = undefined;
    }
    this.#options.onChanged();
  }

  /** Unloads the engine when it runs from `packId` (the model pack or a pack it requires), before files are deleted. */
  async releasePack(packId: PackId): Promise<void> {
    const loaded = this.#engine;
    if (!loaded) return;
    const pack = this.#options.catalog.find((c) => c.id === loaded.packId);
    if (loaded.packId === packId || pack?.requires.includes(packId)) {
      await this.unload();
    }
  }

  #startLoad(resolved: R): void {
    // Only one load may change state: a load for another pack is abandoned.
    this.#loading?.controller.abort();
    const controller = new AbortController();
    const entry = {
      packId: resolved.packId,
      controller,
      promise: this.#load(resolved, controller.signal),
    };
    this.#loading = entry;
    // Nobody may be waiting any more (all requests cancelled); never unhandled.
    entry.promise
      .catch(() => undefined)
      .finally(() => {
        if (this.#loading === entry) this.#loading = undefined;
        this.scheduleIdle();
      });
  }

  async #load(resolved: R, signal: AbortSignal): Promise<E> {
    if (this.#engine && this.#engine.packId !== resolved.packId) {
      const old = this.#engine;
      this.#engine = undefined;
      await old.engine.unload();
    }
    const engine = this.#engine?.engine ?? this.#options.create(resolved);
    this.#engine = { packId: resolved.packId, engine };
    this.#state = "loading";
    this.#failure = undefined;
    this.#options.onChanged();
    try {
      await engine.load(signal);
      signal.throwIfAborted();
    } catch (error) {
      if (this.#engine?.engine === engine) this.#engine = undefined;
      await engine.unload().catch(() => undefined);
      if (signal.aborted) {
        // A load for another pack has taken over the state; leave it alone.
        if (this.#loading?.controller.signal === signal || !this.#loading) {
          this.#state = "not_loaded";
          this.#options.onChanged();
        }
        throw error;
      }
      const message = error instanceof Error ? error.message : String(error);
      this.#state = "failed";
      this.#failure = message;
      this.#options.warn(error);
      this.#options.onChanged();
      throw this.#options.loadFailed(message);
    }
    this.#state = "ready";
    this.#options.onChanged();
    return engine;
  }
}
