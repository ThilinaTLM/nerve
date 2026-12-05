import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test, type TestContext } from "node:test";
import type { PackDefinition, PackState } from "@nervekit/contracts/packs";
import { sleep } from "@nervekit/primitives";
import { makeTempDir, stubFetch, waitFor } from "@nervekit/test-kit";
import { PackService, type ExtractEntryOptions } from "./pack.service.js";

const sha = (data: string | Uint8Array) =>
  createHash("sha256").update(data).digest("hex");

const ARCHIVE = "pretend-archive-bytes";
const LIBRARY = "shared-library";
const MODEL = "model-weights-0123456789";
const VOICE = "voice-bytes";
const OTHER = "other-pack-bytes";

const runtime: PackDefinition = {
  id: "rt",
  kind: "runtime",
  version: "1.0",
  title: "Runtime",
  description: "d",
  license: "MIT",
  source: "example.test",
  requires: [],
  variants: [
    {
      platform: "linux-x64",
      library: "lib.so",
      files: [
        {
          path: "lib.so",
          url: "https://example.test/rt.tgz",
          sha256: sha(ARCHIVE),
          size: ARCHIVE.length,
          extract: { format: "tgz", entry: "pkg/lib.so" },
        },
      ],
    },
  ],
};
const model: PackDefinition = {
  id: "model",
  kind: "speech-model",
  version: "2.0",
  title: "Model",
  description: "d",
  license: "Apache-2.0",
  source: "example.test",
  requires: ["rt"],
  variants: [
    {
      platform: "any",
      files: [
        {
          path: "model.onnx",
          url: "https://example.test/model.onnx",
          sha256: sha(MODEL),
          size: MODEL.length,
        },
        {
          path: "voices/a.bin",
          url: "https://example.test/a.bin",
          sha256: sha(VOICE),
          size: VOICE.length,
        },
      ],
    },
  ],
};
const other: PackDefinition = {
  ...runtime,
  id: "other",
  variants: [
    {
      platform: "any",
      files: [
        {
          path: "o.bin",
          url: "https://example.test/o.bin",
          sha256: sha(OTHER),
          size: OTHER.length,
        },
      ],
    },
  ],
};
const catalog = [runtime, model, other];

const bodies: Record<string, string> = {
  "https://example.test/rt.tgz": ARCHIVE,
  "https://example.test/model.onnx": MODEL,
  "https://example.test/a.bin": VOICE,
  "https://example.test/o.bin": OTHER,
};

function serve(url: string, init: RequestInit | undefined): Response {
  const body = bodies[url];
  if (body === undefined) return new Response("missing", { status: 404 });
  const range = new Headers(init?.headers).get("range");
  if (range) {
    const start = Number(/bytes=(\d+)-/.exec(range)![1]);
    return new Response(body.slice(start), { status: 206 });
  }
  return new Response(body);
}

async function setup(
  t: TestContext,
  options: { platform?: string; stallTimeoutMs?: number } = {},
) {
  const packsPath = join(await makeTempDir(t), "packs");
  const changes: PackState[] = [];
  const removed: string[] = [];
  const extracted: ExtractEntryOptions[] = [];
  const service = new PackService({
    packsPath,
    catalog,
    platform: options.platform ?? "linux-x64",
    extractEntry: async (extract) => {
      extracted.push(extract);
      await writeFile(extract.destination, LIBRARY);
      return { bytes: LIBRARY.length };
    },
    onChanged: (pack) => changes.push(pack),
    beforeRemove: async (id) => void removed.push(id),
    progressIntervalMs: 0,
    retryDelayMs: 0,
    stallTimeoutMs: options.stallTimeoutMs,
  });
  return { service, packsPath, changes, removed, extracted };
}

const finished = (service: PackService, id: string) =>
  waitFor(
    () => {
      const state = service.get(id);
      return state.status !== "downloading" && state;
    },
    { message: `${id} to finish` },
  );

void test("scan keeps valid packs and removes staging, manifest-less and damaged folders", async (t) => {
  const ctx = await setup(t);
  stubFetch(t, serve);
  ctx.service.install("other");
  await finished(ctx.service, "other");
  await mkdir(join(ctx.packsPath, ".staging-model-2.0"), { recursive: true });
  await mkdir(join(ctx.packsPath, "rt", "1.0"), { recursive: true });
  await writeFile(join(ctx.packsPath, "rt", "1.0", "lib.so"), "x");
  await mkdir(join(ctx.packsPath, "model", "2.0"), { recursive: true });
  await writeFile(join(ctx.packsPath, "model", "2.0", "pack.json"), "{");

  const again = new PackService({
    packsPath: ctx.packsPath,
    catalog,
    platform: "linux-x64",
    extractEntry: async () => ({ bytes: 0 }),
    onChanged: () => undefined,
  });
  await again.scan();
  assert.equal(again.get("other").status, "installed");
  assert.equal(again.get("other").diskBytes, OTHER.length);
  assert.equal(again.get("rt").status, "not_installed");
  assert.equal(again.get("model").status, "not_installed");
  assert.deepEqual((await readdir(ctx.packsPath)).sort(), [
    "model",
    "other",
    "rt",
  ]);
  assert.equal(existsSync(join(ctx.packsPath, "rt", "1.0")), false);
  assert.equal(existsSync(join(ctx.packsPath, "model", "2.0")), false);
  assert.equal(existsSync(join(ctx.packsPath, ".staging-model-2.0")), false);
});

void test("installing a model installs its runtime first and writes pack.json last", async (t) => {
  const ctx = await setup(t);
  const { calls } = stubFetch(t, serve);
  await mkdir(join(ctx.packsPath, "model", "1.0"), { recursive: true });
  assert.equal(
    ctx.service.get("model").totalDownloadBytes,
    ARCHIVE.length + MODEL.length + VOICE.length,
  );

  const started = ctx.service.install("model");
  assert.equal(started.status, "downloading");
  assert.equal(ctx.service.get("rt").status, "downloading");
  const state = await finished(ctx.service, "model");

  assert.equal(state.status, "installed");
  assert.equal(ctx.service.get("rt").status, "installed");
  assert.deepEqual(
    calls.map((call) => call.url),
    [
      "https://example.test/rt.tgz",
      "https://example.test/model.onnx",
      "https://example.test/a.bin",
    ],
  );
  assert.equal(ctx.extracted[0]?.entry, "pkg/lib.so");
  assert.equal(ctx.extracted[0]?.format, "tgz");
  const dir = ctx.service.installedDirectory("model")!;
  assert.equal(dir, join(ctx.packsPath, "model", "2.0"));
  assert.equal(await readFile(join(dir, "voices", "a.bin"), "utf8"), VOICE);
  const manifest = JSON.parse(await readFile(join(dir, "pack.json"), "utf8"));
  assert.equal(manifest.files.length, 2);
  const rtManifest = JSON.parse(
    await readFile(
      join(ctx.service.installedDirectory("rt")!, "pack.json"),
      "utf8",
    ),
  );
  assert.equal(rtManifest.files[0].sha256, sha(LIBRARY));
  assert.deepEqual(await readdir(join(ctx.packsPath, "model")), ["2.0"]);
  assert.equal(
    (await readdir(ctx.packsPath)).some((name) => name.startsWith(".staging-")),
    false,
  );
  assert.equal(ctx.changes.at(-1)?.status, "installed");
  assert.equal(
    ctx.service.installedLibrary("rt"),
    join(ctx.service.installedDirectory("rt")!, "lib.so"),
  );

  // Progress covers the whole plan: the total stays fixed and the received
  // bytes never pass it, even after the runtime finished first.
  const total = ARCHIVE.length + MODEL.length + VOICE.length;
  const progress = ctx.changes.filter(
    (change) => change.id === "model" && change.status === "downloading",
  );
  assert.ok(progress.length > 0);
  for (const change of progress) {
    assert.equal(change.totalDownloadBytes, total);
    assert.ok((change.receivedBytes ?? 0) <= total);
  }
  assert.equal(
    ctx.changes.some(
      (change) =>
        change.id === "rt" &&
        change.status === "downloading" &&
        (change.receivedBytes ?? 0) > ARCHIVE.length + MODEL.length,
    ),
    false,
  );
});

void test("a hash mismatch fails the install and installs nothing", async (t) => {
  const ctx = await setup(t);
  stubFetch(t, (url, init) =>
    url.endsWith("model.onnx")
      ? new Response("tampered-bytes-0123456789".slice(0, MODEL.length))
      : serve(url, init),
  );
  ctx.service.install("model");
  const state = await finished(ctx.service, "model");
  assert.equal(state.status, "failed");
  assert.match(state.error ?? "", /failed verification/);
  assert.equal(ctx.service.installedDirectory("model"), undefined);
  assert.equal(existsSync(join(ctx.packsPath, "model")), false);
  // The runtime finished before the failure and stays installed.
  assert.equal(ctx.service.get("rt").status, "installed");
});

void test("a dropped connection resumes the file with a range request", async (t) => {
  const ctx = await setup(t);
  let dropped = false;
  const { calls } = stubFetch(t, (url, init) => {
    if (!url.endsWith("model.onnx") || dropped) return serve(url, init);
    dropped = true;
    // Half the file arrives, then the connection breaks.
    const half = new TextEncoder().encode(MODEL.slice(0, 10));
    return new Response(
      new ReadableStream({
        start(controller) {
          controller.enqueue(half);
        },
        async pull(controller) {
          await sleep(20);
          controller.error(new TypeError("terminated"));
        },
      }),
    );
  });
  ctx.service.install("model");
  const state = await finished(ctx.service, "model");

  assert.equal(state.status, "installed");
  const model = calls.filter((call) => call.url.endsWith("model.onnx"));
  assert.equal(model.length, 2);
  assert.equal(new Headers(model[1]?.init?.headers).get("range"), "bytes=10-");
  const dir = ctx.service.installedDirectory("model")!;
  assert.equal(await readFile(join(dir, "model.onnx"), "utf8"), MODEL);
  const total = ARCHIVE.length + MODEL.length + VOICE.length;
  for (const change of ctx.changes.filter((c) => c.id === "model")) {
    assert.ok((change.receivedBytes ?? 0) <= total);
  }
});

void test("cancel stops the download and removes staging; retry is allowed", async (t) => {
  const ctx = await setup(t);
  let hang = true;
  stubFetch(t, (url, init) => {
    if (!hang || !url.endsWith("o.bin")) return serve(url, init);
    return new Promise<Response>((_, reject) =>
      init?.signal?.addEventListener("abort", () =>
        reject(new DOMException("aborted", "AbortError")),
      ),
    );
  });
  ctx.service.install("other");
  assert.throws(() => ctx.service.install("model"), {
    code: "PACK_INSTALL_BUSY",
  });
  assert.equal(ctx.service.install("other").status, "downloading");
  ctx.service.cancel("other");
  const state = await finished(ctx.service, "other");
  assert.equal(state.status, "not_installed");
  assert.equal(existsSync(join(ctx.packsPath, ".staging-other-1.0")), false);
  hang = false;
  ctx.service.install("other");
  assert.equal((await finished(ctx.service, "other")).status, "installed");
});

void test("a partial download resumes with a Range request", async (t) => {
  const ctx = await setup(t);
  const { calls } = stubFetch(t, serve);
  const staging = join(ctx.packsPath, ".staging-other-1.0");
  await mkdir(staging, { recursive: true });
  await writeFile(join(staging, "o.bin.part"), OTHER.slice(0, 5));
  ctx.service.install("other");
  assert.equal((await finished(ctx.service, "other")).status, "installed");
  assert.equal(new Headers(calls[0]?.init?.headers).get("range"), "bytes=5-");
  assert.equal(
    await readFile(
      join(ctx.service.installedDirectory("other")!, "o.bin"),
      "utf8",
    ),
    OTHER,
  );
});

void test("remove releases the engine first and refuses packs still required", async (t) => {
  const ctx = await setup(t);
  stubFetch(t, serve);
  ctx.service.install("model");
  await finished(ctx.service, "model");
  await assert.rejects(ctx.service.remove("rt"), { code: "PACK_REQUIRED" });
  const state = await ctx.service.remove("model");
  assert.equal(state.status, "not_installed");
  assert.deepEqual(ctx.removed, ["model"]);
  assert.equal(existsSync(join(ctx.packsPath, "model")), false);
  assert.equal((await ctx.service.remove("rt")).status, "not_installed");
});

void test("a platform without a variant is unsupported", async (t) => {
  const ctx = await setup(t, { platform: "win32-arm64" });
  assert.equal(ctx.service.get("rt").status, "unsupported");
  assert.throws(() => ctx.service.install("model"), {
    code: "PACK_UNSUPPORTED",
  });
});

void test("a download that stops receiving bytes is retried", async (t) => {
  const ctx = await setup(t, { stallTimeoutMs: 30 });
  let stalled = false;
  const { calls } = stubFetch(t, (url, init) => {
    if (!url.endsWith("model.onnx") || stalled) return serve(url, init);
    stalled = true;
    return new Promise<Response>((_, reject) =>
      init?.signal?.addEventListener("abort", () =>
        reject(new DOMException("aborted", "AbortError")),
      ),
    );
  });
  ctx.service.install("model");
  assert.equal((await finished(ctx.service, "model")).status, "installed");
  assert.equal(calls.filter((c) => c.url.endsWith("model.onnx")).length, 2);
});

void test("remove refuses a pack that a running download requires", async (t) => {
  const ctx = await setup(t);
  stubFetch(t, (url, init) => {
    if (!url.endsWith("model.onnx")) return serve(url, init);
    return new Promise<Response>((_, reject) =>
      init?.signal?.addEventListener("abort", () =>
        reject(new DOMException("aborted", "AbortError")),
      ),
    );
  });
  ctx.service.install("rt");
  await finished(ctx.service, "rt");
  ctx.service.install("model");
  await assert.rejects(ctx.service.remove("rt"), {
    code: "PACK_INSTALL_BUSY",
  });
  ctx.service.cancel("model");
  await finished(ctx.service, "model");
});
