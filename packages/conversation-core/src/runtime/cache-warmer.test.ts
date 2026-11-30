import assert from "node:assert/strict";
import test from "node:test";
import type { CacheWarmingMode } from "@nervekit/contracts/settings";
import type { CacheWarmingPhase } from "@nervekit/harness/models";
import { createManualTimerCore } from "@nervekit/test-kit";
import type { PiModel } from "../ports.js";
import {
  CacheWarmer,
  type WarmMessage,
  type WarmOptions,
} from "./cache-warmer.js";

const model = {
  id: "opus",
  name: "Opus",
  api: "anthropic-messages",
  provider: "anthropic",
  baseUrl: "https://example.invalid",
  reasoning: true,
  input: ["text"],
  cost: { input: 15, output: 75, cacheRead: 1.5, cacheWrite: 18.75 },
  promptCache: { short: 300 },
  contextWindow: 200_000,
  maxTokens: 32_000,
} as unknown as PiModel;
const selection = { provider: "anthropic", modelId: "opus" };
const TTL_DELAY = 270_000;

function message(stopReason: WarmMessage["stopReason"] = "stop"): WarmMessage {
  return {
    stopReason,
    api: "anthropic-messages",
    provider: "anthropic",
    model: "opus",
    usage: {
      input: 0,
      output: 1,
      cacheRead: 150_000,
      cacheWrite: 0,
      totalTokens: 150_001,
      cost: {
        input: 0,
        output: 0,
        cacheRead: 0.225,
        cacheWrite: 0,
        total: 0.225,
      },
    },
  };
}

function harness(
  overrides: {
    mode?: CacheWarmingMode;
    phase?: CacheWarmingPhase | undefined;
    credentials?: boolean;
    maxConcurrent?: number;
    reply?: (options: WarmOptions) => Promise<WarmMessage>;
  } = {},
) {
  const timers = createManualTimerCore();
  const state = {
    mode: overrides.mode ?? ("streaming" as CacheWarmingMode),
    phase: "phase" in overrides ? overrides.phase : ("streaming" as const),
  };
  const sent: WarmOptions[] = [];
  const persisted: { id: string; message: WarmMessage }[] = [];
  const warmer = new CacheWarmer({
    mode: async () => state.mode,
    phase: () => state.phase,
    credentials: async () =>
      overrides.credentials === false ? undefined : { apiKey: "fresh" },
    stream: (_model, _context, options) => {
      sent.push(options);
      return {
        result: () => (overrides.reply ?? (async () => message()))(options),
      };
    },
    persist: (id, message) => persisted.push({ id, message }),
    timers,
    maxConcurrent: overrides.maxConcurrent,
  });
  const record = (id = "c", options: WarmOptions = { sessionId: id }) =>
    warmer.record(id, state.mode, {
      selection,
      model,
      context: { messages: [] },
      options,
      usage: { input: 10, cacheRead: 0, cacheWrite: 150_000 },
    });
  return { timers, state, sent, persisted, warmer, record };
}

void test("refreshes at 90% of the TTL with a one-token replay and keeps going", async () => {
  const h = harness();
  h.record("c", { sessionId: "c", apiKey: "stale", reasoning: undefined });
  await h.timers.advance(TTL_DELAY - 1);
  assert.equal(h.sent.length, 0);
  await h.timers.advance(1);
  assert.equal(h.sent.length, 1);
  const options = h.sent[0]!;
  assert.equal(options.maxTokens, 1);
  assert.equal(options.maxRetries, 0);
  assert.equal(options.disableContinuation, true);
  assert.equal(options.apiKey, "fresh");
  assert.equal(options.sessionId, "c");
  assert.ok(options.signal);
  assert.equal(h.persisted.length, 1);
  assert.equal(h.persisted[0]!.message.usage.cacheRead, 150_000);
  await h.timers.advance(TTL_DELAY);
  assert.equal(h.sent.length, 2);
  h.warmer.close();
});

void test("a real request cancels the timer and aborts a refresh in flight", async () => {
  let release!: () => void;
  const h = harness({
    reply: (options) =>
      new Promise((resolve) => {
        release = () => resolve(message());
        options.signal!.addEventListener("abort", () =>
          resolve(message("aborted")),
        );
      }),
  });
  h.record();
  await h.timers.advance(TTL_DELAY);
  assert.equal(h.sent.length, 1);
  h.warmer.cancel("c");
  assert.equal(h.sent[0]!.signal!.aborted, true);
  await h.timers.advance(0);
  assert.equal(h.persisted.length, 0);
  assert.equal(h.timers.pending(), 0);
  void release;

  h.record();
  h.warmer.cancel("c");
  await h.timers.advance(TTL_DELAY);
  assert.equal(h.sent.length, 1);
});

void test("re-reads the phase when the refresh is due", async () => {
  const stopped = harness({ phase: undefined });
  stopped.record();
  await stopped.timers.advance(TTL_DELAY);
  assert.equal(stopped.sent.length, 0);
  assert.equal(stopped.timers.pending(), 0);

  const idleInStreamingMode = harness({ phase: "idle" });
  idleInStreamingMode.record();
  await idleInStreamingMode.timers.advance(TTL_DELAY);
  assert.equal(idleInStreamingMode.sent.length, 0);

  const idleMode = harness({ mode: "idle", phase: "idle" });
  idleMode.record();
  await idleMode.timers.advance(TTL_DELAY);
  assert.equal(idleMode.sent.length, 1);
  idleMode.warmer.close();

  const off = harness();
  off.record();
  off.state.mode = "off";
  await off.timers.advance(TTL_DELAY);
  assert.equal(off.sent.length, 0);
});

void test("stops at the maximum age of the real request", async () => {
  const h = harness();
  h.record();
  await h.timers.advance(60 * 60_000 + TTL_DELAY);
  // Refreshes at 4.5, 9, ..., 58.5 min; the one due at 63 min is past the 60 min horizon.
  assert.equal(h.sent.length, 13);
  assert.equal(h.timers.pending(), 0);
});

void test("skips requests that cannot be replayed or have no known TTL", async () => {
  const budgetThinking = harness();
  budgetThinking.record("c", { sessionId: "c", reasoning: "high" });
  const retentionOff = harness();
  retentionOff.record("c", { sessionId: "c", cacheRetention: "none" });
  assert.equal(budgetThinking.timers.pending(), 0);
  assert.equal(retentionOff.timers.pending(), 0);
});

void test("stops when the conversation's model changed or a refresh fails", async () => {
  const changed = harness({ credentials: false });
  changed.record();
  await changed.timers.advance(TTL_DELAY);
  assert.equal(changed.sent.length, 0);
  assert.equal(changed.timers.pending(), 0);

  const failed = harness({ reply: async () => message("error") });
  failed.record();
  await failed.timers.advance(TTL_DELAY);
  assert.equal(failed.sent.length, 1);
  assert.equal(failed.persisted.length, 0);
  assert.equal(failed.timers.pending(), 0);
});

void test("caps refreshes in flight", async () => {
  const releases: (() => void)[] = [];
  const h = harness({
    maxConcurrent: 1,
    reply: () =>
      new Promise((resolve) => releases.push(() => resolve(message()))),
  });
  h.record("a");
  h.record("b");
  await h.timers.advance(TTL_DELAY);
  assert.equal(h.sent.length, 1);
  releases.shift()!();
  await h.timers.advance(0);
  assert.equal(h.sent.length, 2);
  releases.shift()!();
  await h.timers.advance(0);
  assert.equal(h.persisted.length, 2);
  h.warmer.close();
});
