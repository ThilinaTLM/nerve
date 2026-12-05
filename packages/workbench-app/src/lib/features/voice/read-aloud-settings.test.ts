import assert from "node:assert/strict";
import { test } from "node:test";
import type { PackState } from "@nervekit/contracts/packs";
import { defaultSpeechSettings } from "@nervekit/contracts/speech";
import {
  effectiveVoice,
  engineAfterPacksChange,
  packProgress,
  packSource,
  packSummary,
  readAloudModelPack,
  readAloudSwitch,
  saveSpeechSettings,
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

void test("the model row states the size with the runtime and license before download", () => {
  assert.equal(
    packSummary(pack()),
    "115 MB with the speech runtime · Apache-2.0",
  );
  assert.match(
    packSummary(pack({ totalDownloadBytes: 107_000_000 })),
    /^107 MB · /,
  );
});

void test("the model row shows progress while downloading and disk use once installed", () => {
  const downloading = pack({
    status: "downloading",
    receivedBytes: 46_000_000,
  });
  assert.equal(packSummary(downloading), "Downloading · 46 MB of 115 MB");
  assert.equal(packProgress(downloading), 40);
  assert.equal(packProgress(pack()), undefined);
  assert.equal(
    packSummary(pack({ status: "installed", diskBytes: 1_500_000_000 })),
    "Installed · 1.5 GB on disk · Apache-2.0",
  );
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
  assert.equal(packSource(pack({ source: undefined })), undefined);
});

const kokoro = { kind: "local" as const, pack: "kokoro-v1-en" };

void test("a newly installed model becomes the engine", () => {
  assert.deepEqual(
    engineAfterPacksChange(null, [runtime, pack({ status: "installed" })]),
    kokoro,
  );
  assert.equal(engineAfterPacksChange(null, [pack()]), undefined);
  assert.equal(engineAfterPacksChange(null, []), undefined);
});

void test("the engine stays while its pack is installed or downloading, or the catalog is not loaded", () => {
  assert.equal(
    engineAfterPacksChange(kokoro, [pack({ status: "installed" })]),
    undefined,
  );
  assert.equal(
    engineAfterPacksChange(kokoro, [pack({ status: "downloading" })]),
    undefined,
  );
  assert.equal(engineAfterPacksChange(kokoro, []), undefined);
});

void test("a removed or unknown engine pack is cleared or replaced by an installed model", () => {
  assert.equal(engineAfterPacksChange(kokoro, [pack()]), null);
  const unknown = { kind: "local" as const, pack: "gone" };
  assert.equal(engineAfterPacksChange(unknown, [pack()]), null);
  assert.deepEqual(
    engineAfterPacksChange(unknown, [pack({ status: "installed" })]),
    kokoro,
  );
});

void test("the page manages the engine's model, else the default one", () => {
  const settings = { ...defaultSpeechSettings, engine: kokoro };
  const other = pack({ id: "other", status: "installed" });
  assert.equal(
    readAloudModelPack(settings, [other, pack()])?.id,
    "kokoro-v1-en",
  );
  const unknown = {
    ...defaultSpeechSettings,
    engine: { kind: "local" as const, pack: "gone" },
  };
  assert.equal(readAloudModelPack(unknown, [pack(), other])?.id, "other");
  assert.equal(
    readAloudModelPack(unknown, [runtime, pack()])?.id,
    "kokoro-v1-en",
  );
  assert.equal(readAloudModelPack(unknown, [runtime]), undefined);
});

void test("the switch turns on only with the model installed", () => {
  const on = { ...defaultSpeechSettings, enabled: true, engine: kokoro };
  const off = defaultSpeechSettings;
  assert.deepEqual(readAloudSwitch(off, pack()), {
    checked: false,
    disabled: true,
    needsDownload: true,
  });
  // Starting a download turns read aloud on; it shows on but locked meanwhile.
  assert.deepEqual(readAloudSwitch(on, pack({ status: "downloading" })), {
    checked: true,
    disabled: true,
    needsDownload: false,
  });
  // A failed download reads as off and asks for the download again.
  assert.deepEqual(readAloudSwitch(on, pack({ status: "failed" })), {
    checked: false,
    disabled: true,
    needsDownload: true,
  });
  assert.deepEqual(readAloudSwitch(on, pack({ status: "installed" })), {
    checked: true,
    disabled: false,
    needsDownload: false,
  });
  assert.equal(
    readAloudSwitch(off, pack({ status: "installed" })).checked,
    false,
  );
  assert.equal(readAloudSwitch(on, undefined).disabled, true);
});

void test("saving a speech patch updates the draft and saves it at once", () => {
  const draft = { speech: { ...defaultSpeechSettings } };
  const saved: unknown[] = [];
  saveSpeechSettings(draft, (patch, options) => saved.push([patch, options]), {
    highlight: false,
  });
  assert.equal(draft.speech.highlight, false);
  assert.equal(draft.speech.speed, 1);
  assert.deepEqual(saved, [
    [{ speech: { highlight: false } }, { immediate: true }],
  ]);
});

void test("voices are grouped by language, then by name", () => {
  assert.deepEqual(
    voiceChoices(pack().voices ?? []).map((v) => [v.label, v.detail]),
    [
      ["Emma", "British English, female"],
      ["Adam", "American English, male"],
      ["Heart", "American English, female"],
    ],
  );
});

void test("unknown or unset voices fall back to the pack default", () => {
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

void test("the load line describes each engine state", () => {
  assert.equal(
    speechStatusLine({ state: "ready" }),
    "Loaded · unloads after 5 idle minutes",
  );
  assert.equal(
    speechStatusLine({ state: "failed", reason: "Pack damaged." }),
    "Could not load the model: Pack damaged.",
  );
  assert.equal(
    speechStatusLine({ state: "unavailable", reason: "Read aloud is off." }),
    "Read aloud is off.",
  );
});
