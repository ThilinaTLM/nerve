import type { AssistantMessagePayload } from "@nervekit/contracts/core";
import type { ModelSelection } from "@nervekit/contracts/models";
import type { CacheWarmingMode } from "@nervekit/contracts/settings";
import {
  CACHE_WARMING_MAX_AGE_MS,
  CACHE_WARMING_MAX_IDLE_AGE_MS,
  evaluateCacheWarming,
  getCacheWarmingDelayMs,
  getCacheWarmingRequestOptions,
  getPromptCacheTtlMs,
  isCacheWarmingReplayable,
  type CacheWarmingPhase,
  type streamSimpleWithModel,
} from "@nervekit/harness/models";
import type { PiModel } from "../ports.js";

type StreamArgs = Parameters<typeof streamSimpleWithModel>;
export type WarmContext = StreamArgs[1];
export type WarmOptions = NonNullable<StreamArgs[2]>;
export type WarmMessage = Pick<
  AssistantMessagePayload,
  "usage" | "stopReason" | "api" | "provider" | "model" | "errorMessage"
>;

export interface CacheWarmerTimers {
  now(): number;
  setTimeout(callback: () => void, delayMs: number): unknown;
  clearTimeout(handle: unknown): void;
}

const systemTimers: CacheWarmerTimers = {
  now: () => Date.now(),
  setTimeout: (callback, delayMs) => {
    const timer = setTimeout(callback, delayMs);
    timer.unref();
    return timer;
  },
  clearTimeout: (handle) =>
    clearTimeout(handle as ReturnType<typeof setTimeout>),
};

export interface CacheWarmerOptions {
  /** The conversation's current mode, re-read when a refresh is due. */
  mode(conversationId: string): Promise<CacheWarmingMode>;
  /** Re-read when a refresh is due; undefined when the conversation must not warm now. */
  phase(conversationId: string): CacheWarmingPhase | undefined;
  /** Fresh credentials, or undefined when the conversation no longer uses `selection`. */
  credentials(
    conversationId: string,
    selection: ModelSelection,
  ): Promise<Pick<WarmOptions, "apiKey" | "headers"> | undefined>;
  stream(
    model: PiModel,
    context: WarmContext,
    options: WarmOptions,
  ): { result(): Promise<WarmMessage> };
  /** Records the refresh's usage; it was billed even when the entry was cancelled meanwhile. */
  persist(conversationId: string, message: WarmMessage): void;
  debug?(message: string, details: Record<string, unknown>): void;
  timers?: CacheWarmerTimers;
  maxConcurrent?: number;
}

export interface WarmableRequest {
  selection: ModelSelection;
  model: PiModel;
  context: WarmContext;
  /** The request's own options; credentials and the signal are replaced per refresh. */
  options: WarmOptions;
  usage: Pick<
    AssistantMessagePayload["usage"],
    "input" | "cacheRead" | "cacheWrite"
  >;
}

interface Entry extends Omit<WarmableRequest, "usage"> {
  promptTokens: number;
  ttlMs: number;
  delayMs: number;
  /** Time of the real request; bounds how long warming continues. */
  requestedAt: number;
  /** Time the provider last wrote or read the cache entry. */
  cachedAt: number;
  timer?: unknown;
  controller?: AbortController;
}

/**
 * Keeps each conversation's provider prompt cache alive across long pauses by replaying its last
 * request with a one-token cap. Pi owns the policy; this class owns the timers. State is in memory only.
 */
export class CacheWarmer {
  private readonly entries = new Map<string, Entry>();
  private readonly timers: CacheWarmerTimers;
  private readonly maxConcurrent: number;
  private readonly waiting: (() => void)[] = [];
  private inFlight = 0;
  private closed = false;

  constructor(private readonly options: CacheWarmerOptions) {
    this.timers = options.timers ?? systemTimers;
    this.maxConcurrent = options.maxConcurrent ?? 2;
  }

  /** Call after a successful real request with its captured mode; replaces any earlier entry. */
  record(
    conversationId: string,
    mode: CacheWarmingMode,
    request: WarmableRequest,
  ): void {
    this.cancel(conversationId);
    if (this.closed || mode === "off") return;
    const { usage, ...replay } = request;
    const promptTokens = usage.input + usage.cacheRead + usage.cacheWrite;
    if (
      promptTokens <= 0 ||
      !isCacheWarmingReplayable(replay.model, replay.options)
    )
      return;
    const ttlMs = getPromptCacheTtlMs(replay.model, replay.options);
    const delayMs =
      ttlMs === undefined ? undefined : getCacheWarmingDelayMs(ttlMs);
    if (ttlMs === undefined || delayMs === undefined) return;
    const now = this.timers.now();
    const entry: Entry = {
      ...replay,
      promptTokens,
      ttlMs,
      delayMs,
      requestedAt: now,
      cachedAt: now,
    };
    this.entries.set(conversationId, entry);
    this.schedule(conversationId, entry);
  }

  /** Drops the entry and aborts a refresh in flight, so it never overlaps a real request. */
  cancel(conversationId: string): void {
    const entry = this.entries.get(conversationId);
    if (!entry) return;
    this.entries.delete(conversationId);
    if (entry.timer !== undefined) this.timers.clearTimeout(entry.timer);
    entry.controller?.abort();
  }

  close(): void {
    this.closed = true;
    for (const id of [...this.entries.keys()]) this.cancel(id);
    for (const wake of this.waiting.splice(0)) wake();
  }

  private schedule(conversationId: string, entry: Entry): void {
    entry.timer = this.timers.setTimeout(() => {
      entry.timer = undefined;
      void this.warm(conversationId, entry).catch((error: unknown) => {
        this.drop(conversationId, entry, "failed", { error: String(error) });
      });
    }, entry.delayMs);
  }

  private current(conversationId: string, entry: Entry): boolean {
    return !this.closed && this.entries.get(conversationId) === entry;
  }

  private drop(
    conversationId: string,
    entry: Entry,
    reason: string,
    details: Record<string, unknown> = {},
  ): void {
    if (this.current(conversationId, entry)) this.cancel(conversationId);
    this.options.debug?.("Prompt cache warming stopped", {
      conversationId,
      reason,
      ...details,
    });
  }

  private async warm(conversationId: string, entry: Entry): Promise<void> {
    if (!this.current(conversationId, entry)) return;
    const mode = await this.options.mode(conversationId);
    if (!this.current(conversationId, entry)) return;
    const phase = this.options.phase(conversationId);
    if (mode === "off" || !phase || (phase === "idle" && mode !== "idle"))
      return this.drop(conversationId, entry, "phase", { mode, phase });
    const maxAge =
      phase === "idle"
        ? CACHE_WARMING_MAX_IDLE_AGE_MS
        : CACHE_WARMING_MAX_AGE_MS;
    if (this.timers.now() - entry.requestedAt >= maxAge)
      return this.drop(conversationId, entry, "max_age", { phase });
    const decision = evaluateCacheWarming(
      entry.model,
      entry.promptTokens,
      phase,
    );
    if (decision.action !== "warm")
      return this.drop(conversationId, entry, "not_worth_it", {
        phase,
        expectedSavings: decision.expectedSavings,
      });
    const release = await this.acquire();
    try {
      if (!this.current(conversationId, entry)) return;
      const credentials = await this.options.credentials(
        conversationId,
        entry.selection,
      );
      if (!this.current(conversationId, entry)) return;
      if (!credentials)
        return this.drop(conversationId, entry, "model_changed");
      // A refresh that cannot reach the provider before the entry expires would only write it again.
      if (this.timers.now() >= entry.cachedAt + entry.ttlMs)
        return this.drop(conversationId, entry, "expired");
      const controller = new AbortController();
      entry.controller = controller;
      const message = await this.options
        .stream(
          entry.model,
          entry.context,
          getCacheWarmingRequestOptions(
            { ...entry.options, ...credentials },
            controller.signal,
          ),
        )
        .result();
      entry.controller = undefined;
      if (message.stopReason === "error" || message.stopReason === "aborted") {
        if (!controller.signal.aborted)
          this.drop(conversationId, entry, "request_failed", {
            error: message.errorMessage,
          });
        return;
      }
      this.options.persist(conversationId, message);
      if (!this.current(conversationId, entry)) return;
      entry.cachedAt = this.timers.now();
      this.schedule(conversationId, entry);
    } finally {
      release();
    }
  }

  private async acquire(): Promise<() => void> {
    while (this.inFlight >= this.maxConcurrent && !this.closed)
      await new Promise<void>((resolve) => this.waiting.push(resolve));
    this.inFlight++;
    return () => {
      this.inFlight--;
      this.waiting.shift()?.();
    };
  }
}
