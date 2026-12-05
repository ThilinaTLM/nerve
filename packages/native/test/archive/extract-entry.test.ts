import assert from "node:assert/strict";
import {
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { gzipSync } from "node:zlib";
import { archive } from "../../src/index.js";

function tarEntry(name: string, data: Buffer): Buffer {
  const header = Buffer.alloc(512);
  header.write(name, 0, "utf8");
  header.write("0000644\0", 100, "ascii");
  header.write("0000000\0", 108, "ascii");
  header.write("0000000\0", 116, "ascii");
  header.write(data.length.toString(8).padStart(11, "0") + "\0", 124, "ascii");
  header.write("00000000000\0", 136, "ascii");
  header.write("        ", 148, "ascii");
  header.write("0", 156, "ascii");
  header.write("ustar\0" + "00", 257, "ascii");
  let sum = 0;
  for (const byte of header) sum += byte;
  header.write(sum.toString(8).padStart(6, "0") + "\0 ", 148, "ascii");
  const padding = Buffer.alloc((512 - (data.length % 512)) % 512);
  return Buffer.concat([header, data, padding]);
}

test("extractEntry writes only the named entry and enforces the size cap", async (t) => {
  const dir = mkdtempSync(join(tmpdir(), "native-archive-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "a.tgz");
  writeFileSync(
    file,
    gzipSync(
      Buffer.concat([
        tarEntry("pkg/other.txt", Buffer.from("other")),
        tarEntry("pkg/lib/libx.so", Buffer.from("library")),
        Buffer.alloc(1024),
      ]),
    ),
  );
  assert.equal(archive.isAvailable(), true);
  const destination = join(dir, "out", "libx.so");
  const result = await archive.extractEntry({
    archivePath: file,
    format: "tgz",
    entry: "pkg/lib/libx.so",
    destination,
    maxBytes: 100,
  });
  assert.equal(result.bytes, 7);
  assert.equal(readFileSync(destination, "utf8"), "library");
  assert.deepEqual(readdirSync(join(dir, "out")), ["libx.so"]);

  await assert.rejects(
    archive.extractEntry({
      archivePath: file,
      format: "tgz",
      entry: "pkg/lib/libx.so",
      destination: join(dir, "small"),
      maxBytes: 3,
    }),
    /exceeds/,
  );
  await assert.rejects(
    archive.extractEntry({
      archivePath: file,
      format: "tgz",
      entry: "missing",
      destination: join(dir, "m"),
      maxBytes: 100,
    }),
    /not found/,
  );
  const aborted = AbortSignal.abort();
  await assert.rejects(
    archive.extractEntry({
      archivePath: file,
      format: "tgz",
      entry: "pkg/lib/libx.so",
      destination: join(dir, "z"),
      maxBytes: 100,
      signal: aborted,
    }),
  );
});
