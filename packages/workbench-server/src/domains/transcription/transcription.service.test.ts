import assert from "node:assert/strict";
import { test } from "node:test";
import type {
  PackDefinition,
  PackInstallStatus,
} from "@nervekit/contracts/packs";
import type { TranscriptionSettings } from "@nervekit/contracts/settings";
import type { TranscriptionStatus } from "@nervekit/contracts/transcription";
import { createManualTimerCore, flush } from "@nervekit/test-kit";
import { ApplicationError } from "../../core/application-error.js";
import type { DictationClip } from "./dictation-clip-recorder.js";
import type {
  LocalTranscriptionEngine,
  ResolvedLocalTranscription,
} from "./local-transcription-engine.js";
import type {
  TranscriptionAudio,
  TranscriptionContext,
} from "./transcription-engine.js";
import {
  TRANSCRIPTION_IDLE_UNLOAD_MS,
  TranscriptionService,
} from "./transcription.service.js";

const parakeet = (id: string) =>
  ({
    id,
    kind: "transcription-model",
    requires: ["rt"],
    transcription: {
      engine: "parakeet-tdt",
      files: {
        encoder: "enc.onnx",
        decoderJoint: "dec.onnx",
        preprocessor: "pre.onnx",
        vocab: "vocab.txt",
      },
      languages: ["en"],
    },
  }) as unknown as PackDefinition;
const catalog = [
  { id: "rt", kind: "runtime", requires: [] } as unknown as PackDefinition,
  parakeet("parakeet-tdt-0.6b-v3"),
  parakeet("parakeet-tdt-110m-en"),
];

const V3 = "parakeet-tdt-0.6b-v3";
const SMALL = "parakeet-tdt-110m-en";

class FakeLocalEngine {
  loads = 0;
  unloads = 0;
  failLoad: Error | undefined;
  gate: Promise<void> | undefined;
  calls: Array<{ audio: TranscriptionAudio; context: TranscriptionContext }> =
    [];
  text = "hello nerve kit";
  async load(): Promise<void> {
    this.loads += 1;
    if (this.failLoad) throw this.failLoad;
  }
  async transcribe(audio: TranscriptionAudio, context: TranscriptionContext) {
    this.calls.push({ audio, context });
    await this.gate;
    context.signal?.throwIfAborted();
    return { text: this.text };
  }
  async unload(): Promise<void> {
    this.unloads += 1;
  }
}

const upload = {
  data: new Uint8Array([1, 2, 3]),
  mimeType: "audio/wav",
  durationMs: 1000,
};

function setup(settings: Partial<TranscriptionSettings> = {}) {
  const current: TranscriptionSettings = {
    enabled: true,
    model: null,
    languages: ["en"],
    vocabulary: ["NerveKit"],
    ...settings,
  };
  const status: Record<string, PackInstallStatus> = {
    rt: "installed",
    [V3]: "installed",
    [SMALL]: "not_installed",
  };
  const state = { connected: false, native: true };
  const engine = new FakeLocalEngine();
  const clock = createManualTimerCore();
  const published: TranscriptionStatus[] = [];
  const created: ResolvedLocalTranscription[] = [];
  const chatGptCalls: string[] = [];
  const clips: DictationClip[] = [];
  const service = new TranscriptionService({
    settings: () => current,
    catalog,
    packStatus: (id) => status[id] ?? "not_installed",
    packDirectory: (id) =>
      status[id] === "installed" ? `/packs/${id}` : undefined,
    runtimeLibrary: () => "/packs/rt/lib.so",
    chatGptConnected: async () => state.connected,
    createChatGptEngine: (model) => ({
      transcribe: async () => {
        chatGptCalls.push(model);
        return { text: "from chatgpt" };
      },
    }),
    createLocalEngine: (resolved) => {
      created.push(resolved);
      return engine as unknown as LocalTranscriptionEngine;
    },
    onChanged: (next) => published.push(next),
    nativeAvailable: () => state.native,
    clock,
    joinPath: (a, b) => `${a}/${b}`,
    recordClip: (clip) => clips.push(clip),
  });
  return {
    clips,
    service,
    current,
    status,
    state,
    engine,
    clock,
    published,
    created,
    chatGptCalls,
  };
}

void test("Automatic follows the ChatGPT sign-in, then the best installed local model, then the best offered here", async () => {
  const ctx = setup();
  ctx.state.connected = true;
  assert.deepEqual((await ctx.service.dictation()).model, {
    provider: "chatgpt",
    id: "gpt-4o-transcribe",
  });
  ctx.state.connected = false;
  assert.deepEqual((await ctx.service.dictation()).model, {
    provider: "local",
    pack: V3,
  });
  ctx.status[V3] = "not_installed";
  ctx.status[SMALL] = "installed";
  assert.deepEqual((await ctx.service.dictation()).model, {
    provider: "local",
    pack: SMALL,
  });
  ctx.status[SMALL] = "not_installed";
  assert.deepEqual((await ctx.service.dictation()).model, {
    provider: "local",
    pack: V3,
  });
  ctx.status[V3] = "unsupported";
  assert.deepEqual((await ctx.service.dictation()).model, {
    provider: "local",
    pack: SMALL,
  });
});

void test("dictation is ready only when it is on and the model in effect is usable", async () => {
  const ctx = setup();
  assert.deepEqual(await ctx.service.dictation(), {
    ready: true,
    model: { provider: "local", pack: V3 },
  });
  const reason = async () => {
    const state = await ctx.service.dictation();
    return state.ready ? "ready" : state.reason;
  };
  ctx.status[V3] = "not_installed";
  assert.equal(await reason(), "model_not_installed");
  ctx.status[V3] = "downloading";
  assert.equal(await reason(), "model_downloading");
  ctx.status[V3] = "unsupported";
  ctx.status[SMALL] = "unsupported";
  assert.equal(await reason(), "unsupported_platform");
  ctx.status[V3] = "installed";
  ctx.state.native = false;
  assert.equal(await reason(), "unsupported_platform");
  ctx.state.native = true;
  ctx.current.model = { provider: "chatgpt", id: "gpt-4o-mini-transcribe" };
  assert.equal(await reason(), "chatgpt_not_connected");
  ctx.state.connected = true;
  assert.equal(await reason(), "ready");
  ctx.current.enabled = false;
  assert.equal(await reason(), "off");
});

void test("a clip is rejected with the code that says why dictation cannot run", async () => {
  const ctx = setup({ enabled: false });
  await assert.rejects(ctx.service.transcribe(upload), {
    code: "DICTATION_DISABLED",
  });
  ctx.current.enabled = true;
  ctx.status[V3] = "not_installed";
  await assert.rejects(ctx.service.transcribe(upload), {
    code: "DICTATION_NOT_READY",
    options: { details: { reason: "model_not_installed" } },
  });
});

void test("upload limits apply to every model", async () => {
  const ctx = setup();
  await assert.rejects(
    ctx.service.transcribe({ ...upload, data: new Uint8Array() }),
    {
      code: "EMPTY_AUDIO",
    },
  );
  await assert.rejects(
    ctx.service.transcribe({ ...upload, mimeType: "video/mp4" }),
    {
      code: "UNSUPPORTED_AUDIO_TYPE",
    },
  );
  await assert.rejects(
    ctx.service.transcribe({ ...upload, durationMs: 9 * 60_000 }),
    {
      code: "AUDIO_DURATION_TOO_LONG",
    },
  );
});

void test("a ChatGPT model is called without loading anything", async () => {
  const ctx = setup({ model: { provider: "chatgpt", id: "gpt-transcribe" } });
  ctx.state.connected = true;
  assert.deepEqual(await ctx.service.transcribe(upload), {
    text: "from chatgpt",
  });
  assert.deepEqual(ctx.chatGptCalls, ["gpt-transcribe"]);
  assert.equal(ctx.created.length, 0);
});

void test("a local clip loads the model once, gets its vocabulary context, and the model unloads when idle", async () => {
  const ctx = setup();
  assert.deepEqual(await ctx.service.transcribe(upload), {
    text: "hello nerve kit",
  });
  await ctx.service.transcribe(upload);
  assert.equal(ctx.engine.loads, 1);
  assert.deepEqual(ctx.created[0], {
    packId: V3,
    runtimeLibraryPath: "/packs/rt/lib.so",
    encoderPath: `/packs/${V3}/enc.onnx`,
    decoderJointPath: `/packs/${V3}/dec.onnx`,
    preprocessorPath: `/packs/${V3}/pre.onnx`,
    vocabPath: `/packs/${V3}/vocab.txt`,
  });
  assert.deepEqual(ctx.engine.calls[0]?.context.vocabulary, ["NerveKit"]);
  await flush();
  assert.equal((await ctx.service.status()).engine.state, "ready");
  await ctx.clock.advance(TRANSCRIPTION_IDLE_UNLOAD_MS);
  await flush();
  assert.equal(ctx.engine.unloads, 1);
  assert.equal((await ctx.service.status()).engine.state, "idle");
});

void test("a second clip while one runs is busy and retryable", async () => {
  const ctx = setup();
  let open!: () => void;
  ctx.engine.gate = new Promise<void>((resolve) => (open = resolve));
  const first = ctx.service.transcribe(upload);
  await flush();
  await assert.rejects(ctx.service.transcribe(upload), {
    code: "DICTATION_BUSY",
    options: { retryable: true },
  });
  open();
  await first;
  await ctx.service.transcribe(upload);
});

void test("a load failure is reported once and the next clip retries", async () => {
  const ctx = setup();
  ctx.engine.failLoad = new Error("bad model");
  await assert.rejects(ctx.service.transcribe(upload), {
    code: "DICTATION_ENGINE_FAILED",
  });
  await flush();
  const failed = (await ctx.service.status()).engine;
  assert.equal(failed.state, "failed");
  assert.match(failed.reason ?? "", /bad model/);
  ctx.engine.failLoad = undefined;
  await ctx.service.transcribe(upload);
  assert.equal(ctx.engine.loads, 2);
});

void test("turning dictation off, changing the model or deleting its pack unloads the engine", async () => {
  const ctx = setup();
  await ctx.service.transcribe(upload);
  ctx.current.enabled = false;
  await ctx.service.reconcile();
  assert.equal(ctx.engine.unloads, 1);

  ctx.current.enabled = true;
  await ctx.service.transcribe(upload);
  ctx.current.model = { provider: "chatgpt", id: "gpt-4o-transcribe" };
  await ctx.service.reconcile();
  assert.equal(ctx.engine.unloads, 2);

  ctx.current.model = null;
  await ctx.service.transcribe(upload);
  await ctx.service.releasePack("rt");
  assert.equal(ctx.engine.unloads, 3);
});

void test("status changes are published in order, without repeats", async () => {
  const ctx = setup();
  await ctx.service.transcribe(upload);
  await ctx.service.reconcile();
  await ctx.service.reconcile();
  // Each publication reads the state when its turn comes, so a load that
  // finishes at once may skip "loading"; an unchanged status never repeats.
  const states = ctx.published.map((status) => status.engine.state);
  assert.equal(states.at(-1), "ready");
  assert.equal(
    new Set(ctx.published.map((s) => JSON.stringify(s))).size,
    states.length,
  );
  await ctx.service.unload();
  assert.equal(ctx.published.at(-1)?.engine.state, "idle");
});

void test("a saved pack that is not a transcription model is not installed, not unsupported", async () => {
  const ctx = setup({ model: { provider: "local", pack: "rt" } });
  const state = await ctx.service.dictation();
  assert.equal(state.ready, false);
  assert.equal(!state.ready && state.reason, "model_not_installed");
});

void test("a download in progress is published as model_downloading", async () => {
  const ctx = setup();
  await ctx.service.reconcile();
  ctx.status[V3] = "downloading";
  await ctx.service.reconcile();
  const last = ctx.published.at(-1)?.dictation;
  assert.equal(last && !last.ready && last.reason, "model_downloading");
});

void test("records each settled dictation after the response, with the pre-correction text and failures", async () => {
  const ctx = setup();
  ctx.engine.transcribe = async () => ({
    text: "hello NerveKit",
    rawText: "hello nerve kit",
  });
  assert.deepEqual(await ctx.service.transcribe(upload), {
    text: "hello NerveKit",
  });
  assert.equal(ctx.clips.length, 0, "written after the response");
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(ctx.clips.length, 1);
  assert.equal(ctx.clips[0]?.provider, "local");
  assert.equal(ctx.clips[0]?.model, V3);
  assert.equal(ctx.clips[0]?.rawText, "hello nerve kit");
  assert.equal(ctx.clips[0]?.vocabularyTerms, 1);
  assert.equal(ctx.clips[0]?.error, null);

  ctx.engine.transcribe = async () => {
    throw new ApplicationError(502, "EMPTY_TRANSCRIPTION", "No speech.");
  };
  await assert.rejects(ctx.service.transcribe(upload));
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(ctx.clips[1]?.error, "EMPTY_TRANSCRIPTION");
  assert.equal(ctx.clips[1]?.text, null);

  ctx.state.connected = true;
  await ctx.service.transcribe(upload);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(ctx.clips[2]?.provider, "chatgpt");
  assert.equal(ctx.clips[2]?.rawText, "from chatgpt");
});
