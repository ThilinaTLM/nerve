import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { encodeFrame, FrameDecoder, MAX_FRAME_BYTES } from "../src/frames.js";
import { check, checkFrame, schema } from "./support/schema.js";

type Fixture = {
  method: string;
  frame: { k: string; p?: unknown; ok?: unknown; e?: unknown };
};

const read = (name: string) =>
  JSON.parse(
    readFileSync(
      new URL(`../protocol/fixtures/${name}`, import.meta.url),
      "utf8",
    ),
    (_key, value) =>
      value && typeof value === "object" && "$base64" in value
        ? Buffer.from(value.$base64 as string, "base64")
        : value,
  );

test("every fixture matches the schema and every method has fixtures", () => {
  const fixtures = read("frames.json") as Fixture[];
  const seen = new Set<string>();
  for (const { method, frame } of fixtures) {
    checkFrame(frame);
    if (frame.k === "req") {
      check(method, "params", frame.p);
      seen.add(`${method} params`);
    } else if (frame.k === "ev") {
      check(method, "event", frame.e);
      seen.add(`${method} event`);
    } else if (frame.k === "res" && "ok" in frame) {
      check(method, "result", frame.ok);
      seen.add(`${method} result`);
    }
  }
  for (const [method, definition] of Object.entries(schema["x-methods"]))
    for (const part of ["params", "result", "event"] as const)
      if (definition[part])
        assert.ok(seen.has(`${method} ${part}`), `${method} ${part}`);
});

test("encoded fixtures decode to their frames and encode to their bytes", () => {
  for (const { name, frame, base64 } of read("encoded.json")) {
    const bytes = Buffer.from(base64 as string, "base64");
    const [decoded] = new FrameDecoder().push(bytes);
    assert.equal(JSON.stringify(decoded), JSON.stringify(frame), name);
    assert.deepEqual(encodeFrame(frame), bytes, name);
  }
});

test("attachments restore by path, in pieces and without collisions", () => {
  const frame = {
    k: "req",
    id: 1,
    m: "stream",
    p: {
      arguments: { type: "image", data: { $att: 0 }, $bin: 0 },
      content: [{ type: "image", data: "abc", mimeType: "image/png" }],
      audio: Buffer.from([0, 255]),
    },
  };
  const bytes = Buffer.concat([encodeFrame(frame), encodeFrame(frame)]);
  const decoder = new FrameDecoder();
  const frames: unknown[] = [];
  for (const byte of bytes) frames.push(...decoder.push(Buffer.from([byte])));
  assert.deepEqual(frames, [frame, frame]);
  assert.equal(JSON.stringify(frames[0]), JSON.stringify(frame));
});

test("an oversized frame is refused before it is read", () => {
  const header = Buffer.alloc(8);
  header.writeUInt32BE(MAX_FRAME_BYTES, 0);
  header.writeUInt32BE(1, 4);
  assert.throws(() => new FrameDecoder().push(header), /size limit/);
});
