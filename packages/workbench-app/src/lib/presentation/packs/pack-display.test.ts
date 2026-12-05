import assert from "node:assert/strict";
import { test } from "node:test";
import type { PackState } from "@nervekit/contracts/packs";
import {
  formatPackBytes,
  packDownloadingLine,
  packProgress,
  packSource,
} from "./pack-display";

function pack(overrides: Partial<PackState> = {}): PackState {
  return {
    id: "kokoro-v1-en",
    kind: "speech-model",
    title: "Kokoro v1.0 (English)",
    description: "US and British English voices.",
    license: "Apache-2.0",
    source: "huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX",
    version: "1.0",
    requires: ["onnxruntime"],
    status: "not_installed",
    downloadBytes: 107_000_000,
    totalDownloadBytes: 115_000_000,
    ...overrides,
  };
}

void test("sizes read in KB, MB or GB", () => {
  assert.equal(formatPackBytes(512), "1 KB");
  assert.equal(formatPackBytes(137_000_000), "137 MB");
  assert.equal(formatPackBytes(1_500_000_000), "1.5 GB");
});

void test("download progress counts the whole install", () => {
  const downloading = pack({
    status: "downloading",
    receivedBytes: 46_000_000,
  });
  assert.equal(packProgress(downloading), 40);
  assert.equal(
    packDownloadingLine(downloading),
    "Downloading · 46 MB of 115 MB",
  );
  assert.equal(packProgress(pack()), undefined);
});

void test("the source reads as a short name with the full URL", () => {
  assert.deepEqual(packSource(pack()), {
    label: "Hugging Face",
    url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX",
  });
  assert.deepEqual(packSource(pack({ source: "https://example.org/m" })), {
    label: "example.org",
    url: "https://example.org/m",
  });
});
