import assert from "node:assert/strict";
import { test } from "node:test";
import type { PackDefinition } from "@nervekit/contracts/packs";
import {
  defaultSpeechSettings,
  type SpeechSettings,
  type SpeechStatus,
} from "@nervekit/contracts/speech";
import { createManualTimerCore, flush } from "@nervekit/test-kit";
import type {
  ResolvedLocalEngine,
  SpeechChunk,
  SpeechEngine,
  SpeechSynthesisOptions,
} from "./speech-engine.js";
import { SPEECH_IDLE_UNLOAD_MS, SpeechService } from "./speech.service.js";

const runtime = { id: "rt", kind: "runtime", requires: [] };
const kokoro = {
  id: "kokoro",
  requires: ["rt"],
  speech: {
    engine: "kokoro",
    sampleRate: 24000,
    model: "model.onnx",
    voicesDir: "voices",
    defaultVoice: "af_heart",
    voices: [
      { id: "af_heart", label: "Heart", language: "en-US" },
      { id: "bm_george", label: "George", language: "en-GB" },
    ],
  },
} as unknown as PackDefinition;
const catalog = [runtime as unknown as PackDefinition, kokoro];

class FakeEngine implements SpeechEngine {
  loads = 0;
  loadGate: Promise<void> | undefined;
  unloads = 0;
  failLoad: Error | undefined;
  calls: Array<{ text: string } & SpeechSynthesisOptions> = [];
  gate: Promise<void> | undefined;
  async load(signal?: AbortSignal): Promise<void> {
    this.loads += 1;
    await this.loadGate;
    signal?.throwIfAborted();
    if (this.failLoad) throw this.failLoad;
  }
  async *synthesize(
    text: string,
    options: SpeechSynthesisOptions,
  ): AsyncIterable<SpeechChunk> {
    this.calls.push({ text, ...options });
    yield { sampleRate: 24000, samples: new Int16Array([1, 2]) };
    await this.gate;
    options.signal?.throwIfAborted();
    yield { sampleRate: 24000, samples: new Int16Array([3]) };
  }
  async unload(): Promise<void> {
    this.unloads += 1;
  }
}

function setup(overrides: Partial<SpeechSettings> = {}) {
  const settings: SpeechSettings = {
    ...defaultSpeechSettings,
    enabled: true,
    engine: { kind: "local", pack: "kokoro" },
    ...overrides,
  };
  const installed = new Set(["rt", "kokoro"]);
  const engine = new FakeEngine();
  const clock = createManualTimerCore();
  const statuses: SpeechStatus[] = [];
  const created: ResolvedLocalEngine[] = [];
  const service = new SpeechService({
    settings: () => settings,
    catalog,
    packDirectory: (id) => (installed.has(id) ? `/packs/${id}` : undefined),
    runtimeLibrary: (id) =>
      installed.has(id) ? `/packs/${id}/lib.so` : undefined,
    createEngine: (resolved) => {
      created.push(resolved);
      return engine;
    },
    onChanged: (status) => statuses.push(status),
    clock,
    joinPath: (a, b) => `${a}/${b}`,
  });
  return { service, settings, installed, engine, clock, statuses, created };
}

async function drain(iterable: AsyncIterable<SpeechChunk>) {
  const out: SpeechChunk[] = [];
  for await (const chunk of iterable) out.push(chunk);
  return out;
}

void test("status is unavailable until read aloud is on and the packs are installed", () => {
  const off = setup({ enabled: false });
  assert.equal(off.service.status().state, "unavailable");
  const missing = setup();
  missing.installed.delete("kokoro");
  assert.equal(missing.service.status().state, "unavailable");
  missing.installed.add("kokoro");
  missing.installed.delete("rt");
  assert.match(missing.service.status().reason ?? "", /runtime/);
  missing.installed.add("rt");
  assert.equal(missing.service.status().state, "not_loaded");
});

void test("open maps disabled and unavailable to their error codes", async () => {
  await assert.rejects(setup({ enabled: false }).service.open({ text: "hi" }), {
    code: "SPEECH_DISABLED",
  });
  const missing = setup();
  missing.installed.delete("kokoro");
  await assert.rejects(missing.service.open({ text: "hi" }), {
    code: "SPEECH_UNAVAILABLE",
  });
});

void test("loads on first request, resolves paths and streams; a new request replaces the running one", async () => {
  const ctx = setup();
  const session = await ctx.service.open({ text: "Hello there." });
  assert.deepEqual(
    ctx.statuses.map((s) => s.state),
    ["loading", "ready"],
  );
  assert.deepEqual(ctx.created[0], {
    packId: "kokoro",
    sampleRate: 24000,
    voices: ["af_heart", "bm_george"],
    defaultVoice: "af_heart",
    runtimeLibraryPath: "/packs/rt/lib.so",
    modelPath: "/packs/kokoro/model.onnx",
    voicesDir: "/packs/kokoro/voices",
  });
  const chunks = await drain(session.chunks());
  assert.equal(chunks.length, 2);

  // Opened but never read: a new request stops it and goes ahead.
  await ctx.service.open({ text: "abandoned" });
  const next = await ctx.service.open({
    text: "second",
    voice: "bm_george",
    speed: 1.5,
  });
  await drain(next.chunks());
  assert.equal(ctx.engine.loads, 1);
  assert.equal(ctx.engine.calls[1]?.voice, "bm_george");
  assert.equal(ctx.engine.calls[1]?.speed, 1.5);
});

void test("a new reading waits for the running one to finish its sentence, then replaces it", async () => {
  const ctx = setup();
  let release!: () => void;
  ctx.engine.gate = new Promise((resolve) => (release = resolve));
  const first = await ctx.service.open({ text: "first" });
  const iterator = first.chunks()[Symbol.asyncIterator]();
  await iterator.next(); // first sentence out; the engine is mid-synthesis

  let opened = false;
  const second = ctx.service.open({ text: "second" }).then((session) => {
    opened = true;
    return session;
  });
  await Promise.resolve();
  assert.equal(opened, false);

  release();
  await assert.rejects(iterator.next(), { name: "AbortError" });
  ctx.engine.gate = undefined;
  const chunks = await drain((await second).chunks());
  assert.equal(chunks.length, 2);
  assert.equal(ctx.engine.calls.at(-1)?.text, "second");
});

void test("an unknown voice falls back to the pack default", async () => {
  const ctx = setup({ voice: "nobody" });
  await drain((await ctx.service.open({ text: "hi" })).chunks());
  assert.equal(ctx.engine.calls[0]?.voice, "af_heart");
});

void test("unloads after five idle minutes, not while reading", async () => {
  const ctx = setup();
  const session = await ctx.service.open({ text: "hi" });
  await ctx.clock.advance(SPEECH_IDLE_UNLOAD_MS * 2);
  assert.equal(ctx.engine.unloads, 0);
  await drain(session.chunks());
  await ctx.clock.advance(SPEECH_IDLE_UNLOAD_MS - 1);
  assert.equal(ctx.engine.unloads, 0);
  await ctx.clock.advance(1);
  await flush();
  assert.equal(ctx.engine.unloads, 1);
  assert.equal(ctx.service.status().state, "not_loaded");
  // The next request loads again.
  await drain((await ctx.service.open({ text: "hi" })).chunks());
  assert.equal(ctx.engine.loads, 2);
});

void test("turning read aloud off or changing the engine pack unloads the model", async () => {
  const ctx = setup();
  await drain((await ctx.service.open({ text: "hi" })).chunks());
  ctx.settings.enabled = false;
  await ctx.service.reconcile();
  assert.equal(ctx.engine.unloads, 1);
  assert.equal(ctx.service.status().state, "unavailable");

  ctx.settings.enabled = true;
  await drain((await ctx.service.open({ text: "hi" })).chunks());
  ctx.settings.engine = { kind: "local", pack: "other" };
  await ctx.service.reconcile();
  assert.equal(ctx.engine.unloads, 2);
});

void test("releasePack unloads a running reading and the engine", async () => {
  const ctx = setup();
  let release!: () => void;
  ctx.engine.gate = new Promise((resolve) => (release = resolve));
  const session = await ctx.service.open({ text: "long" });
  const reading = drain(session.chunks()).catch((error: Error) => error);
  await flush();
  const released = ctx.service.releasePack("rt");
  release();
  await released;
  const result = await reading;
  assert.ok(result instanceof Error);
  assert.equal(ctx.engine.unloads, 1);
  assert.equal(ctx.service.status().state, "not_loaded");
});

void test("a failed load reports failed, then the next request retries", async () => {
  const ctx = setup();
  ctx.engine.failLoad = new Error("bad library");
  await assert.rejects(ctx.service.open({ text: "hi" }), {
    code: "SPEECH_UNAVAILABLE",
  });
  const status = ctx.service.status();
  assert.equal(status.state, "failed");
  assert.match(status.reason ?? "", /bad library/);
  ctx.engine.failLoad = undefined;
  await drain((await ctx.service.open({ text: "hi" })).chunks());
  assert.equal(ctx.service.status().state, "ready");
});

void test("concurrent opens load once and never synthesize at the same time", async () => {
  const ctx = setup();
  let running = 0;
  let maxConcurrent = 0;
  const synthesize = ctx.engine.synthesize.bind(ctx.engine);
  ctx.engine.synthesize = async function* (text, options) {
    running += 1;
    maxConcurrent = Math.max(maxConcurrent, running);
    try {
      yield* synthesize(text, options);
    } finally {
      running -= 1;
    }
  };
  const opens = [1, 2, 3].map((n) =>
    ctx.service.open({ text: `t${n}` }).then(
      (session) => drain(session.chunks()).catch(() => []),
      (error: { code?: string }) => error.code,
    ),
  );
  await Promise.all(opens);
  assert.equal(ctx.engine.loads, 1);
  assert.equal(maxConcurrent, 1);
  // The newest request wins.
  assert.equal(ctx.engine.calls.at(-1)?.text, "t3");
});

void test("a request that is already aborted does not load the model", async () => {
  const ctx = setup();
  await assert.rejects(
    ctx.service.open({ text: "hi", signal: AbortSignal.abort() }),
    { name: "AbortError" },
  );
  assert.equal(ctx.engine.loads, 0);
});

void test("a request replacing one during the first load shares that load", async () => {
  const ctx = setup();
  let finishLoad!: () => void;
  ctx.engine.loadGate = new Promise<void>((resolve) => (finishLoad = resolve));
  const first = ctx.service.open({ text: "one" });
  const firstResult = first.then(
    () => "opened",
    (error: { name?: string; code?: string }) => error.code ?? error.name,
  );
  await Promise.resolve();
  const second = ctx.service.open({ text: "two" });
  finishLoad();
  assert.notEqual(await firstResult, "opened");
  const chunks = await drain((await second).chunks());
  assert.equal(chunks.length, 2);
  assert.equal(ctx.engine.loads, 1);
  assert.equal(ctx.service.status().state, "ready");
});

void test("a takeover that times out keeps the running reading as the one to wait for", async () => {
  const ctx = setup();
  let running = 0;
  let maxConcurrent = 0;
  const synthesize = ctx.engine.synthesize.bind(ctx.engine);
  ctx.engine.synthesize = async function* (text, options) {
    running += 1;
    maxConcurrent = Math.max(maxConcurrent, running);
    try {
      yield* synthesize(text, options);
    } finally {
      running -= 1;
    }
  };
  let finishSentence!: () => void;
  ctx.engine.gate = new Promise<void>((resolve) => (finishSentence = resolve));
  const p = await ctx.service.open({ text: "slow" });
  const reading = p.chunks()[Symbol.asyncIterator]();
  await reading.next();
  const pending = reading.next();
  const b = ctx.service.open({ text: "b" });
  await Promise.resolve();
  await ctx.clock.advance(5_000);
  await assert.rejects(b, { code: "SPEECH_BUSY" });
  const c = ctx.service.open({ text: "c" });
  await Promise.resolve();
  assert.equal(running, 1);
  finishSentence();
  await pending.catch(() => undefined);
  await drain((await c).chunks());
  assert.equal(maxConcurrent, 1);
});
