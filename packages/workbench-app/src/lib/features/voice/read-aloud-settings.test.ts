import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { PackState } from "@nervekit/contracts/packs";
import { defaultSpeechSettings } from "@nervekit/contracts/speech";
import {
  effectiveVoice,
  engineAfterPacksChange,
  packProgress,
  packSummary,
  speechStatusLine,
  voiceChoices,
} from "./read-aloud-settings";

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
    voices: [
      { id: "bf_emma", label: "Emma", language: "en-GB", gender: "female" },
      { id: "af_heart", label: "Heart", language: "en-US", gender: "female" },
      { id: "am_adam", label: "Adam", language: "en-US", gender: "male" },
    ],
    defaultVoice: "af_heart",
    ...overrides,
  };
}

const runtime = pack({
  id: "onnxruntime",
  kind: "runtime",
  voices: undefined,
  defaultVoice: undefined,
});

describe("model card", () => {
  it("states the size with the runtime, license and source before download", () => {
    assert.equal(
      packSummary(pack()),
      "115 MB with the speech runtime · Apache-2.0 · huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX",
    );
    assert.match(
      packSummary(pack({ totalDownloadBytes: 107_000_000 })),
      /^107 MB · /,
    );
  });

  it("shows progress while downloading and disk use once installed", () => {
    const downloading = pack({
      status: "downloading",
      receivedBytes: 46_000_000,
    });
    assert.equal(packSummary(downloading), "Downloading · 46 MB of 115 MB");
    assert.equal(packProgress(downloading), 40);
    assert.equal(packProgress(pack()), undefined);
    assert.match(
      packSummary(pack({ status: "installed", diskBytes: 1_500_000_000 })),
      /^Installed · 1\.5 GB on disk · Apache-2\.0/,
    );
  });
});

describe("engineAfterPacksChange", () => {
  it("selects a newly installed model when no engine is set", () => {
    assert.deepEqual(
      engineAfterPacksChange(null, [runtime, pack({ status: "installed" })]),
      { kind: "local", pack: "kokoro-v1-en" },
    );
    assert.equal(engineAfterPacksChange(null, [pack()]), undefined);
    assert.equal(engineAfterPacksChange(null, []), undefined);
  });

  it("keeps the engine while its pack is installed or downloading", () => {
    const engine = { kind: "local" as const, pack: "kokoro-v1-en" };
    assert.equal(
      engineAfterPacksChange(engine, [pack({ status: "installed" })]),
      undefined,
    );
    assert.equal(
      engineAfterPacksChange(engine, [pack({ status: "downloading" })]),
      undefined,
    );
    // Not loaded yet: leave it.
    assert.equal(engineAfterPacksChange(engine, []), undefined);
  });

  it("clears the engine once its pack is removed", () => {
    assert.equal(
      engineAfterPacksChange({ kind: "local", pack: "kokoro-v1-en" }, [pack()]),
      null,
    );
  });
});

describe("voices", () => {
  it("groups voices by language, then by name", () => {
    assert.deepEqual(
      voiceChoices(pack().voices ?? []).map((v) => [v.label, v.detail]),
      [
        ["Emma", "British English, female"],
        ["Adam", "American English, male"],
        ["Heart", "American English, female"],
      ],
    );
  });

  it("falls back to the pack default for unknown or unset voices", () => {
    const installed = pack({ status: "installed" });
    assert.equal(effectiveVoice(defaultSpeechSettings, installed), "af_heart");
    assert.equal(
      effectiveVoice({ ...defaultSpeechSettings, voice: "am_adam" }, installed),
      "am_adam",
    );
    assert.equal(
      effectiveVoice({ ...defaultSpeechSettings, voice: "gone" }, installed),
      "af_heart",
    );
  });
});

describe("speechStatusLine", () => {
  it("describes each engine state", () => {
    assert.equal(speechStatusLine({ state: "loading" }), "Loading model…");
    assert.equal(
      speechStatusLine({ state: "failed", reason: "Pack damaged." }),
      "Could not load the model: Pack damaged.",
    );
    assert.equal(
      speechStatusLine({ state: "unavailable", reason: "Read aloud is off." }),
      "Read aloud is off.",
    );
  });
});
