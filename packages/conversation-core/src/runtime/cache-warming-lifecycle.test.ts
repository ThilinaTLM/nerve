import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import test from "node:test";
import type { CacheWarmingMode } from "@nervekit/contracts/settings";
import { registerAgentScriptedProvider } from "@nervekit/harness/models";
import { createManualTimerCore, makeTempDir } from "@nervekit/test-kit";
import { join } from "node:path";
import { ConversationCore } from "../core.js";
import type { WarmOptions } from "./cache-warmer.js";
import {
  configureTest,
  createConversation,
  options,
  waitUntil,
} from "./lifecycle-test-helpers.js";

void test("an idle conversation's cache is refreshed, billed without reordering it, and cancelled by the next request", async (t) => {
  const directory = await makeTempDir(t, "nerve-cache-warming-");
  const provider = registerAgentScriptedProvider({
    provider: `warm-${randomUUID()}`,
    model: "test",
    steps: [
      { type: "assistantText", text: "First" },
      { type: "assistantText", text: "Second" },
      { type: "assistantText", text: "Third" },
    ],
  });
  const timers = createManualTimerCore(Date.now());
  let mode: CacheWarmingMode = "idle";
  const warms: { messages: number; options: WarmOptions }[] = [];
  const opts = options(
    directory,
    join(directory, "core.sqlite"),
    {
      resolve: async () => ({
        model: {
          ...provider.getModel("test")!,
          cost: { input: 3, output: 15, cacheRead: 1, cacheWrite: 1000 },
          promptCache: { short: 300 },
        },
        apiKey: "key",
      }),
    },
    {
      execute: async () => {
        throw new Error("No tools expected");
      },
      isReplaySafe: () => false,
    },
  );
  opts.cacheWarming = {
    mode: () => mode,
    timers,
    stream: (_model, context, options) => {
      warms.push({ messages: context.messages.length, options });
      return {
        result: async () => ({
          stopReason: "length",
          api: "faux",
          provider: provider.getModel("test")!.provider,
          model: "test",
          usage: {
            input: 0,
            output: 1,
            cacheRead: 5000,
            cacheWrite: 0,
            totalTokens: 5001,
            cost: {
              input: 0,
              output: 0,
              cacheRead: 0.005,
              cacheWrite: 0,
              total: 0.005,
            },
          },
        }),
      };
    },
  };
  const core = new ConversationCore(opts);
  try {
    await createConversation(core, "c");
    await configureTest(opts, core, "c", {
      model: { provider: provider.getModel("test")!.provider, modelId: "test" },
    });
    await core.start();
    core.submitInput({
      conversationId: "c",
      inputId: "in_1",
      source: "user",
      text: "Hi",
    });
    await waitUntil(
      () =>
        core.getUsage("c").own.responseCount === 1 &&
        core.getSnapshot("c").conversation.status === "idle",
    );
    const before = core.getSnapshot("c").conversation.updatedAt;

    await timers.advance(270_000);
    assert.equal(warms.length, 1);
    assert.equal(warms[0]!.options.maxTokens, 1);
    assert.equal(warms[0]!.options.disableContinuation, true);
    assert.equal(warms[0]!.options.sessionId, "c");
    // The replay repeats the request exactly: system prompt plus the one user message.
    assert.equal(warms[0]!.messages, 1);
    const history = core.getHistory("c", { limit: 1 });
    assert.equal(history[0]!.type, "system_event");
    assert.equal(
      history[0]!.type === "system_event" && history[0]!.payload.subtype,
      "cache_warm",
    );
    assert.equal(core.getSnapshot("c").conversation.updatedAt, before);
    const tree = core.getTree("c");
    assert.ok(tree.every((node) => node.id !== history[0]!.id));
    const usage = core.getUsage("c").own;
    assert.equal(usage.responseCount, 1);
    assert.equal(usage.cacheWarmCount, 1);
    assert.equal(usage.cacheWarmCost, 0.005);

    // The next real request replaces the entry; settings changes apply when a refresh is due.
    core.submitInput({
      conversationId: "c",
      inputId: "in_2",
      source: "user",
      text: "Again",
    });
    await waitUntil(
      () =>
        core.getUsage("c").own.responseCount === 2 &&
        core.getSnapshot("c").conversation.status === "idle",
    );
    mode = "streaming";
    await timers.advance(270_000);
    assert.equal(warms.length, 1);
    assert.equal(timers.pending(), 0);

    // A lead whose turn ended after delegating keeps warming while a sub-agent still works.
    core.submitInput({
      conversationId: "c",
      inputId: "in_3",
      source: "user",
      text: "Delegate",
    });
    await waitUntil(
      () =>
        core.getUsage("c").own.responseCount === 3 &&
        core.getSnapshot("c").conversation.status === "idle",
    );
    await core.createConversation({
      id: "child",
      projectId: "proj_test",
      parentConversationId: "c",
    });
    opts.storage.events.append({
      id: "evt_child_started",
      conversationId: "child",
      type: "system_event",
      llmRepresentation: "none",
      turnId: null,
      inputId: null,
      payload: { subtype: "execution_state", transition: "started" },
      createdAt: new Date().toISOString(),
    });
    await timers.advance(270_000);
    assert.equal(warms.length, 2);
    assert.equal(warms[1]!.options.sessionId, "c");
  } finally {
    await core.close();
    provider.unregister();
  }
});
