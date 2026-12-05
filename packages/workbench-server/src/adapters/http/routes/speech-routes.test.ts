import assert from "node:assert/strict";
import { test } from "node:test";
import {
  SPEECH_STREAM_CONTENT_TYPE,
  SpeechFrameDecoder,
  type SpeechFrame,
} from "@nervekit/contracts/speech";
import { ApplicationError } from "../../../core/application-error.js";
import type { SpeechSession } from "../../../domains/speech/speech.service.js";
import { createSpeechRoutes } from "./speech-routes.js";

function routes(
  open: (request: {
    text: string;
    signal?: AbortSignal;
  }) => Promise<SpeechSession>,
) {
  return createSpeechRoutes({ speech: { open } as never });
}

const post = (body: unknown, signal?: AbortSignal) =>
  new Request("http://localhost/speech/synthesize", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
    signal,
  });

async function frames(response: Response): Promise<SpeechFrame[]> {
  const decoder = new SpeechFrameDecoder();
  const out: SpeechFrame[] = [];
  const reader = response.body!.getReader();
  for (let r = await reader.read(); !r.done; r = await reader.read()) {
    out.push(...decoder.push(r.value));
  }
  return out;
}

function session(
  chunks: () => AsyncIterable<{ sampleRate: number; samples: Int16Array }>,
  onClose = () => undefined,
): SpeechSession {
  return { sampleRate: 24000, chunks, close: onClose };
}

void test("streams a header, one pcm frame per chunk and an end frame", async () => {
  let closed = 0;
  const app = routes(async () =>
    session(
      async function* () {
        yield { sampleRate: 24000, samples: new Int16Array([1, -2]) };
        yield { sampleRate: 24000, samples: new Int16Array([3]) };
      },
      () => void closed++,
    ),
  );
  const response = await app.request(post({ text: "Hello." }));
  assert.equal(
    response.headers.get("content-type"),
    SPEECH_STREAM_CONTENT_TYPE,
  );
  const decoded = await frames(response);
  assert.deepEqual(
    decoded.map((frame) => frame.type),
    ["header", "pcm", "pcm", "end"],
  );
  assert.deepEqual(
    decoded[0] && decoded[0].type === "header" ? decoded[0].header : undefined,
    { sampleRate: 24000, channels: 1, format: "s16le" },
  );
  assert.ok(closed >= 1);
});

void test("a chunk with a text range is announced by a mark frame", async () => {
  const app = routes(async () =>
    session(async function* () {
      yield {
        sampleRate: 24000,
        samples: new Int16Array([1]),
        start: 0,
        end: 6,
      };
      yield { sampleRate: 24000, samples: new Int16Array([2]) };
    }),
  );
  const decoded = await frames(await app.request(post({ text: "Hello." })));
  assert.deepEqual(
    decoded.map((frame) => frame.type),
    ["header", "mark", "pcm", "pcm", "end"],
  );
  assert.deepEqual(decoded[1], { type: "mark", start: 0, end: 6 });
});

void test("errors before streaming are JSON HTTP errors", async () => {
  const busy = routes(async () => {
    throw new ApplicationError(
      429,
      "SPEECH_BUSY",
      "Another reading is in progress.",
    );
  });
  const response = await busy.request(post({ text: "Hello." }));
  assert.equal(response.status, 429);
  assert.equal(
    ((await response.json()) as { error: { code: string } }).error.code,
    "SPEECH_BUSY",
  );

  const invalid = await busy.request(post({ text: "" }));
  assert.equal(invalid.status, 400);
  assert.equal(
    ((await invalid.json()) as { error: { code: string } }).error.code,
    "INVALID_REQUEST",
  );
});

void test("a failure mid-stream ends the body with an error frame", async () => {
  const app = routes(async () =>
    session(async function* () {
      yield { sampleRate: 24000, samples: new Int16Array([1]) };
      throw new Error("engine crashed");
    }),
  );
  const decoded = await frames(await app.request(post({ text: "Hello." })));
  assert.deepEqual(
    decoded.map((frame) => frame.type),
    ["header", "pcm", "error"],
  );
  const last = decoded.at(-1);
  assert.equal(last?.type === "error" ? last.error.code : "", "SPEECH_FAILED");
});

void test("cancelling the response stops synthesis and releases the session", async () => {
  let closed = 0;
  let produced = 0;
  const app = routes(async () =>
    session(
      async function* () {
        for (;;) {
          produced += 1;
          yield { sampleRate: 24000, samples: new Int16Array(4) };
        }
      },
      () => void closed++,
    ),
  );
  const response = await app.request(post({ text: "Hello." }));
  const reader = response.body!.getReader();
  await reader.read();
  await reader.read();
  await reader.cancel();
  assert.equal(closed, 1);
  const seen = produced;
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(produced, seen);
});
