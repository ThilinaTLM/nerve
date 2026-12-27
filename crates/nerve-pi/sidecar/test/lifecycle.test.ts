/* eslint-disable @typescript-eslint/no-explicit-any -- the frames and provider bodies are untyped JSON */
import assert from "node:assert/strict";
import { test } from "node:test";
import { buildDevScript } from "../src/providers/dev-bench-script.js";
import { startFakeProvider } from "./support/fakeProvider.js";
import { startSidecar } from "./support/sidecar.js";

test("requests before `hello` and unknown methods fail", async () => {
  const sidecar = await startSidecar({ hello: false });
  await assert.rejects(sidecar.call("catalog.get"), { code: "bad_request" });
  assert.deepEqual(await sidecar.call("ping"), {});
  await assert.rejects(
    sidecar
      .call("hello", {
        protocol: 1,
        version: "x",
        devBench: false,
        testProviders: false,
        oauthRefresh: true,
      })
      .then(() => sidecar.call("test.scripted.register", { steps: [] })),
    { code: "unsupported" },
  );
});

test("the dev bench model answers from the transcript", async () => {
  const sidecar = await startSidecar({ hello: { devBench: true } });
  const { models } = await sidecar.call("catalog.get");
  const bench = models.find((model: any) => model.faux);
  assert.equal(bench.provider, "nerve-dev-scripted");
  const { message } = await sidecar.call("stream", {
    model: bench,
    context: {
      messages: [{ role: "user", content: "qa-sandbox-ask-7", timestamp: 1 }],
    },
    options: {},
  });
  const turn = buildDevScript("qa-sandbox-ask-7")[0];
  assert.equal(message.content[1].text, turn.text);
});

test("dictation sends one multipart request and returns any status", async () => {
  const fake = await startFakeProvider();
  const sidecar = await startSidecar();
  const params = {
    url: `${fake.url}/transcribe`,
    accessToken: "token",
    accountId: "account",
    fields: [
      ["duration_ms", "1200"],
      ["model", "gpt-transcribe"],
      ["languages[]", "en"],
    ],
    fileName: "whisper.wav",
    mimeType: "audio/wav",
    audio: Buffer.from([82, 73, 70, 70, 0, 255]),
  };
  assert.deepEqual(await sidecar.call("chatgpt.transcribe", params), {
    status: 200,
    statusText: "OK",
    body: '{"text":"hello"}',
  });
  const request = fake.requests.at(-1)!;
  assert.equal(request.headers.authorization, "Bearer token");
  assert.equal(request.headers["chatgpt-account-id"], "account");
  assert.match(String(request.headers["oai-device-id"]), /^[0-9a-f-]{36}$/);
  assert.match(String(request.headers["user-agent"]), /Chrome\/131/);
  const body = request.body.toString("latin1");
  assert.deepEqual(
    [...body.matchAll(/; name="([^"]+)"/g)].map((match) => match[1]),
    ["file", "duration_ms", "model", "languages[]"],
  );
  assert.ok(body.includes('filename="whisper.wav"'));
  assert.ok(request.body.includes(params.audio));

  const limited = await sidecar.call("chatgpt.transcribe", {
    ...params,
    url: `${fake.url}/transcribe/limit`,
  });
  assert.equal(limited.status, 429);
  await assert.rejects(
    sidecar.call(
      "chatgpt.transcribe",
      { ...params, url: `${fake.url}/transcribe/hang` },
      AbortSignal.timeout(200),
    ),
    { code: "cancelled" },
  );
  await assert.rejects(
    sidecar.call("chatgpt.transcribe", {
      ...params,
      url: "http://127.0.0.1:1/transcribe",
    }),
    { code: "provider" },
  );
});

test("`shutdown` answers and exits; a closed stdin exits", async () => {
  const sidecar = await startSidecar();
  assert.deepEqual(await sidecar.call("shutdown"), {});
  assert.equal(await sidecar.exited, 0);

  const orphan = await startSidecar();
  orphan.child.stdin.end();
  assert.equal(await orphan.exited, 0);
  assert.equal(orphan.log.stderr, "");
});
