import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { describe, it } from "node:test";
import { makeTempDir } from "@nervekit/test-kit";
import { createFilesystemContentRoutes } from "../../../src/adapters/http/routes/filesystem-content-routes.js";
import { parseByteRange } from "../../../src/domains/filesystem/media-stream.js";

describe("parseByteRange", () => {
  it("parses single ranges", () => {
    assert.deepEqual(parseByteRange("bytes=0-9", 100), { start: 0, end: 9 });
    assert.deepEqual(parseByteRange("bytes=90-", 100), { start: 90, end: 99 });
    assert.deepEqual(parseByteRange("bytes=-10", 100), { start: 90, end: 99 });
    assert.deepEqual(parseByteRange("bytes=-500", 100), { start: 0, end: 99 });
    assert.deepEqual(parseByteRange("bytes=50-500", 100), {
      start: 50,
      end: 99,
    });
  });

  it("ignores multi-range and malformed headers", () => {
    for (const header of [
      undefined,
      "",
      "bytes=0-1,5-6",
      "bytes=-",
      "bytes=a-b",
      "items=0-1",
      "bytes=9-3",
    ])
      assert.equal(parseByteRange(header, 100), undefined, String(header));
  });

  it("flags unsatisfiable ranges", () => {
    assert.equal(parseByteRange("bytes=100-", 100), "unsatisfiable");
    assert.equal(parseByteRange("bytes=-0", 100), "unsatisfiable");
    assert.equal(parseByteRange("bytes=0-", 0), "unsatisfiable");
  });
});

describe("GET /filesystem/media", () => {
  async function setup(t: { after(fn: () => Promise<void>): void }) {
    const root = await makeTempDir(t);
    const wav = Buffer.alloc(1000);
    for (let i = 0; i < wav.length; i++) wav[i] = i % 251;
    await writeFile(join(root, "tone.wav"), wav);
    await writeFile(join(root, "page.html"), "<h1>x</h1>");
    await mkdir(join(root, "dir.mp4"));
    const app = createFilesystemContentRoutes({
      getProject: () => ({ directory: root }),
    } as never);
    const get = (path: string, headers: Record<string, string> = {}) =>
      app.request(
        `/filesystem/media?projectId=p&path=${encodeURIComponent(path)}`,
        { headers },
      );
    return { get, wav };
  }

  it("serves the full file with media headers", async (t) => {
    const { get, wav } = await setup(t);
    const res = await get("tone.wav");
    assert.equal(res.status, 200);
    assert.equal(res.headers.get("content-type"), "audio/wav");
    assert.equal(res.headers.get("accept-ranges"), "bytes");
    assert.equal(res.headers.get("content-length"), "1000");
    assert.equal(res.headers.get("x-content-type-options"), "nosniff");
    assert.equal(res.headers.get("cache-control"), "private, no-cache");
    assert.deepEqual(Buffer.from(await res.arrayBuffer()), wav);
  });

  it("serves partial content", async (t) => {
    const { get, wav } = await setup(t);
    const res = await get("tone.wav", { Range: "bytes=10-19" });
    assert.equal(res.status, 206);
    assert.equal(res.headers.get("content-range"), "bytes 10-19/1000");
    assert.equal(res.headers.get("content-length"), "10");
    assert.deepEqual(
      Buffer.from(await res.arrayBuffer()),
      wav.subarray(10, 20),
    );
  });

  it("answers 416 for unsatisfiable ranges", async (t) => {
    const { get } = await setup(t);
    const res = await get("tone.wav", { Range: "bytes=2000-" });
    assert.equal(res.status, 416);
    assert.equal(res.headers.get("content-range"), "bytes */1000");
  });

  it("answers 304 for a matching ETag", async (t) => {
    const { get } = await setup(t);
    const etag = (await get("tone.wav")).headers.get("etag");
    assert.ok(etag);
    const res = await get("tone.wav", { "If-None-Match": etag });
    assert.equal(res.status, 304);
  });

  it("rejects non-media files, directories and missing files with 404", async (t) => {
    const { get } = await setup(t);
    for (const path of ["page.html", "dir.mp4", "missing.mp4"]) {
      const res = await get(path);
      assert.equal(res.status, 404, path);
      assert.equal(res.headers.get("content-type")?.includes("json"), true);
    }
  });
});
