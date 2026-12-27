/* eslint-disable @typescript-eslint/no-explicit-any -- the frames and provider bodies are untyped JSON */
import assert from "node:assert/strict";
import { test } from "node:test";
import { customModel, startFakeProvider } from "./support/fakeProvider.js";
import { startSidecar } from "./support/sidecar.js";

const fake = await startFakeProvider();
const sidecar = await startSidecar({ hello: { oauthRefresh: true } });

const user = (content: unknown) => ({ role: "user", content, timestamp: 1 });
const stream = async (
  model: object,
  options: object = { apiKey: "key" },
  extra: { context?: object; signal?: AbortSignal; mode?: "warm" } = {},
) => {
  const events: any[] = [];
  const result = await sidecar.call(
    "stream",
    {
      model,
      context: extra.context ?? { messages: [user("hi")] },
      options,
      ...(extra.mode ? { mode: extra.mode } : {}),
    },
    extra.signal,
    (event) => events.push(event),
  );
  return { events, ...result };
};

test("a custom model streams text and a tool call", async () => {
  const image = Buffer.from("not really a png").toString("base64");
  const { events, message, classification } = await stream(
    customModel(fake.url, "ok"),
    { apiKey: "key", headers: { "x-extra": "1" }, sessionId: "conv_1" },
    {
      context: {
        systemPrompt: "be brief",
        messages: [
          user([
            { type: "text", text: "hi" },
            { type: "image", data: image, mimeType: "image/png" },
          ]),
        ],
        tools: [
          {
            name: "read",
            description: "Read",
            parameters: {
              type: "object",
              properties: { path: { type: "string" } },
            },
          },
        ],
      },
    },
  );
  assert.equal(message.stopReason, "toolUse");
  assert.equal(message.content[0].text, "Hi 😀!");
  assert.deepEqual(message.content[1].arguments, { path: "a" });
  assert.deepEqual(classification, {
    retryable: false,
    contextOverflow: false,
  });
  assert.deepEqual(events, [
    { type: "start" },
    { type: "text_delta", contentIndex: 0, delta: "Hi " },
    { type: "text_delta", contentIndex: 0, delta: "😀!" },
    { type: "toolcall_start", contentIndex: 1, id: "call_1", name: "read" },
    { type: "toolcall_delta", contentIndex: 1, delta: '{"pa' },
    { type: "toolcall_delta", contentIndex: 1, delta: 'th":"a"}' },
  ]);
  const request = fake.requests.at(-1)!;
  assert.equal(request.headers.authorization, "Bearer key");
  assert.equal(request.headers["x-extra"], "1");
  assert.ok(request.body.includes(`data:image/png;base64,${image}`));
  assert.equal(request.json.tools[0].function.name, "read");
});

test("an Anthropic-shaped custom model streams a tool call", async () => {
  const { events, message } = await stream(
    customModel(fake.url, "claude", {
      api: "anthropic-messages",
      baseUrl: fake.url,
      provider: "proxy",
    }),
  );
  assert.equal(message.content[0].id, "toolu_1");
  assert.ok(
    events.some(
      (event: any) => event.type === "toolcall_start" && event.id === "toolu_1",
    ),
  );
});

test("failures arrive as results with their classification", async () => {
  const busy = await stream(customModel(fake.url, "busy"), {
    apiKey: "key",
  });
  assert.equal(busy.message.stopReason, "error");
  assert.equal(busy.classification.retryable, true);
  const full = await stream(customModel(fake.url, "full"));
  assert.deepEqual(full.classification, {
    retryable: false,
    contextOverflow: true,
  });
  const keyless = await stream(customModel(fake.url, "ok"), {});
  assert.equal(
    keyless.message.errorMessage,
    "Provider is not configured: local",
  );
  await assert.rejects(
    stream(customModel(fake.url, "ok", { provider: "odd", api: "nope" })),
    { message: "Unsupported pi-ai API for custom provider: nope" },
  );
});

test("cancel ends a hanging stream as aborted", async () => {
  const controller = new AbortController();
  const events: any[] = [];
  const result = sidecar.call(
    "stream",
    {
      model: customModel(fake.url, "hang"),
      context: { messages: [user("hi")] },
      options: { apiKey: "key" },
    },
    controller.signal,
    (event) => {
      events.push(event);
      if (event.type === "text_delta") controller.abort();
    },
  );
  assert.equal((await result).message.stopReason, "aborted");
  assert.deepEqual(await sidecar.call("ping"), {});
});

test("OpenCode requests get a session header; warming caps the output", async () => {
  const opencode = customModel(fake.url, "ok", { provider: "opencode" });
  await stream(opencode);
  const session = () =>
    Object.entries(fake.requests.at(-1)!.headers).find(([name]) =>
      name.includes("session"),
    )?.[1];
  assert.match(String(session()), /^[0-9a-f-]{36}$/);
  await stream(opencode, { apiKey: "key", sessionId: "conv_9" });
  assert.equal(session(), "conv_9");

  await stream(
    customModel(fake.url, "ok"),
    { apiKey: "key", maxTokens: 500 },
    { mode: "warm" },
  );
  const body = fake.requests.at(-1)!.json;
  assert.equal(body.max_completion_tokens ?? body.max_tokens, 1);
});

test("the faux model echoes every prompt without credentials", async () => {
  const { models } = await sidecar.call("catalog.get");
  const faux = models[0];
  assert.equal(faux.provider, "nerve-faux");
  for (const prompt of ["one", "two"]) {
    const { message } = await stream(
      faux,
      {},
      { context: { messages: [user(prompt)] } },
    );
    assert.match(message.content[0].text, new RegExp(`prompt: “${prompt}”`));
  }
});

test("a scripted provider replays its steps", async () => {
  const { model } = await sidecar.call("test.scripted.register", {
    steps: [
      { type: "toolCall", name: "read", args: { path: "a" }, id: "t1" },
      { type: "error", message: "boom" },
    ],
  });
  const first = await stream(model, {});
  assert.equal(first.message.content[0].id, "t1");
  const second = await stream(model, {});
  assert.equal(second.message.errorMessage, "RETRYABLE: boom");
  assert.equal(second.classification.retryable, true);
});

test("warming policy and session cleanup answer", async () => {
  const model = customModel(fake.url, "ok", {
    promptCache: { short: 300 },
    cost: { input: 3, output: 15, cacheRead: 0.3, cacheWrite: 3.75 },
  });
  assert.deepEqual(await sidecar.call("warming.plan", { model, options: {} }), {
    replayable: true,
    ttlMs: 300_000,
    delayMs: 270_000,
  });
  const decision = await sidecar.call("warming.evaluate", {
    model,
    promptTokens: 100_000,
    phase: "streaming",
  });
  assert.equal(decision.action, "warm");
  await sidecar.call("session.cleanup", { sessionIds: ["conv_1"] });
  assert.equal(sidecar.hello.warming.maxAgeMs, 3_600_000);
});
