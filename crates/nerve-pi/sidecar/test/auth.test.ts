/* eslint-disable @typescript-eslint/no-explicit-any -- the frames and provider bodies are untyped JSON */
import assert from "node:assert/strict";
import { test } from "node:test";
import { startFakeProvider } from "./support/fakeProvider.js";
import { startSidecar } from "./support/sidecar.js";

const fake = await startFakeProvider();
const env = { NERVE_TEST_OAUTH_URL: fake.url };
const PROVIDER = "nerve-test-oauth";
const oauth = (expiresInMs: number) => ({
  type: "oauth",
  access: "stored",
  refresh: "stored-refresh",
  expires: Date.now() + expiresInMs,
  extra: "kept",
});
const model = {
  id: "m",
  provider: PROVIDER,
  api: "openai-completions",
  baseUrl: `${fake.url}/v1`,
  headers: { "x-model": "1" },
};

test("the catalog lists providers, and stored keys resolve", async () => {
  const sidecar = await startSidecar({
    credentials: { openai: { type: "api_key", key: "sk-test" } },
  });
  const { providers, models } = await sidecar.call("catalog.get");
  const anthropic = providers.find((p: any) => p.id === "anthropic");
  assert.equal(anthropic.supportsApiKey, true);
  assert.ok(anthropic.oauth);
  const openai = models.find((m: any) => m.provider === "openai");
  assert.ok(openai.supportedThinkingLevels.length > 0);
  assert.deepEqual(await sidecar.call("auth.check"), [
    { provider: "openai", type: "api_key" },
  ]);
  const resolved = await sidecar.call("auth.resolve", { model: openai });
  assert.equal(resolved.apiKey, "sk-test");
  assert.deepEqual(await sidecar.call("auth.apiKey", { provider: "openai" }), {
    apiKey: "sk-test",
  });
  assert.equal(await sidecar.call("auth.resolve", { model }), null);
});

test("sign-in prompts through the server and stores the credential", async () => {
  const sidecar = await startSidecar({ env });
  const events: any[] = [];
  await sidecar.call(
    "auth.login",
    { provider: PROVIDER, deviceId: "device-1" },
    undefined,
    (event) => events.push(event.notify),
  );
  assert.equal(events[0].url, `${fake.url}/oauth/authorize?device=device-1`);
  assert.deepEqual(sidecar.log.prompts, [
    { type: "manual_code", message: "Paste the code" },
  ]);
  assert.match(String(sidecar.credentials.get(PROVIDER)?.access), /^access-/);
  assert.equal(sidecar.leases.size, 0);
});

test("a cancelled sign-in stores nothing", async () => {
  const sidecar = await startSidecar({ env });
  const controller = new AbortController();
  sidecar.onPrompt(() => {
    controller.abort();
    return new Promise<string>(() => {});
  });
  await assert.rejects(
    sidecar.call(
      "auth.login",
      { provider: PROVIDER, deviceId: "d" },
      controller.signal,
    ),
    { code: "cancelled" },
  );
  assert.equal(sidecar.credentials.size, 0);
});

test("a token near expiry is refreshed and committed once", async () => {
  const sidecar = await startSidecar({
    env,
    credentials: { [PROVIDER]: oauth(60_000) },
  });
  const before = fake.tokens.count;
  const [first, second] = await Promise.all([
    sidecar.call("auth.resolve", { model }),
    sidecar.call("auth.resolve", { model }),
  ]);
  assert.equal(fake.tokens.count, before + 1);
  assert.equal(first.apiKey, `access-${before + 1}`);
  assert.equal(second.apiKey, first.apiKey);
  assert.equal(first.headers["x-model"], "1");
  assert.deepEqual(sidecar.log.writes, [PROVIDER]);
  assert.equal(sidecar.leases.size, 0);
});

test("a failed refresh releases the lease and keeps the credential", async () => {
  const sidecar = await startSidecar({
    env,
    credentials: { [PROVIDER]: oauth(-1000) },
  });
  fake.tokens.fail = true;
  await assert.rejects(sidecar.call("auth.resolve", { model }), {
    code: "oauth",
    message: /OAuth refresh failed for nerve-test-oauth/,
  });
  fake.tokens.fail = false;
  assert.equal(sidecar.leases.size, 0);
  assert.deepEqual(sidecar.log.writes, []);
});

test("with refresh off no token request is sent", async () => {
  const before = fake.tokens.count;
  const usable = await startSidecar({
    env,
    hello: { oauthRefresh: false },
    credentials: { [PROVIDER]: oauth(60_000) },
  });
  assert.equal((await usable.call("auth.resolve", { model })).apiKey, "stored");
  assert.deepEqual(usable.log.writes, []);

  const expired = await startSidecar({
    env,
    hello: { oauthRefresh: false },
    credentials: { [PROVIDER]: oauth(-1000) },
  });
  const failure = {
    code: "oauth",
    message:
      "The nerve-test-oauth sign-in has expired and OAuth refresh is off (NERVE_OAUTH_REFRESH=off).",
  };
  await assert.rejects(expired.call("auth.resolve", { model }), failure);
  await assert.rejects(
    expired.call("auth.apiKey", { provider: PROVIDER }),
    failure,
  );
  assert.equal(expired.leases.size, 0);
  assert.deepEqual(expired.log.writes, []);
  assert.equal(fake.tokens.count, before);
});

test("a subscription's token decides the request's endpoint", async () => {
  const sidecar = await startSidecar({
    credentials: {
      "github-copilot": {
        type: "oauth",
        access:
          "tid=test;proxy-ep=proxy.business.githubcopilot.com;exp=9999999999;",
        refresh: "github-token",
        expires: Date.now() + 60 * 60_000,
        enterpriseUrl: "github.example.com",
      },
    },
  });
  const { models } = await sidecar.call("catalog.get");
  const copilot = models.find((m: any) => m.provider === "github-copilot");
  const resolved = await sidecar.call("auth.resolve", { model: copilot });
  assert.ok(resolved.apiKey.startsWith("tid=test"));
  assert.equal(resolved.baseUrl, "https://api.business.githubcopilot.com");
});
