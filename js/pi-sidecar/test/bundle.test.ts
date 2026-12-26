/* eslint-disable @typescript-eslint/no-explicit-any -- the frames and provider bodies are untyped JSON */
import assert from "node:assert/strict";
import { test } from "node:test";
import { startSidecar } from "./support/sidecar.js";

// pi loads its sign-in flows and Bedrock lazily, so a module the bundler missed
// only fails here (it once shipped as "Cannot find module dist/anthropic.js").
// The bundle runs from a temp folder, and a dead proxy keeps the real services
// out of reach.
const env = {
  NODE_USE_ENV_PROXY: "1",
  HTTPS_PROXY: "http://127.0.0.1:1",
  HTTP_PROXY: "http://127.0.0.1:1",
  NO_PROXY: "127.0.0.1,localhost",
};
const MISSING = /Cannot find (module|package)|ERR_MODULE_NOT_FOUND/;

test("every sign-in flow starts and cancels", async () => {
  const sidecar = await startSidecar({ env });
  const { providers } = await sidecar.call("catalog.get");
  const signIns = providers.filter((provider: any) => provider.oauth);
  assert.ok(signIns.some((provider: any) => provider.id === "anthropic"));
  for (const { id } of signIns) {
    const controller = new AbortController();
    const stop = () => controller.abort();
    sidecar.onPrompt((prompt: any) => {
      if (prompt.type === "select") return prompt.options[0].id;
      setImmediate(stop);
      return new Promise<string>(() => {});
    });
    const timer = setTimeout(stop, 1_000);
    const failure = await sidecar
      .call(
        "auth.login",
        { provider: id, deviceId: "device" },
        controller.signal,
        () => setImmediate(stop),
      )
      .then(
        () => undefined,
        (error: Error) => error,
      );
    clearTimeout(timer);
    assert.ok(failure, `${id} signed in`);
    assert.doesNotMatch(failure.message, MISSING, id);
  }
});

test("Bedrock loads from the bundle", async () => {
  const sidecar = await startSidecar({
    env: {
      ...env,
      AWS_ACCESS_KEY_ID: "test",
      AWS_SECRET_ACCESS_KEY: "test",
      AWS_REGION: "us-east-1",
      AWS_MAX_ATTEMPTS: "1",
    },
  });
  const { models } = await sidecar.call("catalog.get");
  const model = models.find((each: any) => each.provider === "amazon-bedrock");
  const { message } = await sidecar.call("stream", {
    model: { ...model, baseUrl: "http://127.0.0.1:1" },
    context: { messages: [{ role: "user", content: "hi", timestamp: 1 }] },
    options: {},
  });
  assert.equal(message.stopReason, "error");
  assert.doesNotMatch(message.errorMessage, MISSING);
});
