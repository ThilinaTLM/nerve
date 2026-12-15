import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import {
  blobFromSource,
  setClipboardBackend,
  writeClipboardImage,
  writeClipboardText,
} from "./clipboard.js";

afterEach(() => setClipboardBackend({}));

void test("data: URLs decode locally (CSP forbids fetching them)", async () => {
  const png = await blobFromSource("data:image/png;base64,iVBORw0K");
  assert.equal(png.type, "image/png");
  assert.deepEqual(
    [...new Uint8Array(await png.arrayBuffer())],
    [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a],
  );
  const svg = await blobFromSource(
    `data:image/svg+xml;charset=utf-8,${encodeURIComponent("<svg a='1'/>")}`,
  );
  assert.equal(svg.type, "image/svg+xml");
  assert.equal(await svg.text(), "<svg a='1'/>");
});

void test("an installed backend receives text and PNG bytes", async () => {
  const written: unknown[] = [];
  setClipboardBackend({
    writeText: async (text) => void written.push(text),
    writeImage: async (png) => void written.push([...png]),
  });
  await writeClipboardText("hello");
  await writeClipboardImage(
    new Blob([new Uint8Array([1, 2, 3])], { type: "image/png" }),
  );
  assert.deepEqual(written, ["hello", [1, 2, 3]]);
});
