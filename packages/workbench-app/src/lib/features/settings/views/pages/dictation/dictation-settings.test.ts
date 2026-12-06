import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { PackState } from "@nervekit/contracts/packs";
import {
  automaticSummary,
  dictationNotice,
  dictationSwitch,
  formatSettingLines,
  languagesLabel,
  localModelSummary,
  mergePackList,
  modelChoiceValue,
  modelFromChoice,
  parseLanguageLines,
  parseVocabularyLines,
  uncoveredLanguages,
  usesStructuredTranscriptionContext,
} from "./dictation-settings.js";

function pack(overrides: Partial<PackState> = {}): PackState {
  return {
    id: "parakeet-tdt-110m-en",
    kind: "transcription-model",
    title: "Parakeet TDT 110M (English)",
    description: "Small English model.",
    license: "CC-BY-4.0",
    source: "huggingface.co/OpenVoiceOS/nvidia-parakeet-tdt_ctc-110m-onnx",
    version: "1.0",
    requires: ["onnxruntime"],
    status: "not_installed",
    downloadBytes: 137_000_000,
    totalDownloadBytes: 137_000_000,
    languages: ["en"],
    ...overrides,
  };
}

const small = { provider: "local" as const, pack: "parakeet-tdt-110m-en" };
const gpt = { provider: "chatgpt" as const, id: "gpt-4o-transcribe" as const };

describe("transcription settings helpers", () => {
  it("describes structured context only for gpt-transcribe", () => {
    assert.equal(
      usesStructuredTranscriptionContext({
        provider: "chatgpt",
        id: "gpt-transcribe",
      }),
      true,
    );
    assert.equal(usesStructuredTranscriptionContext(gpt), false);
    assert.equal(usesStructuredTranscriptionContext(small), false);
  });

  it("round-trips model choices through radio values", () => {
    for (const model of [null, gpt, small]) {
      assert.deepEqual(modelFromChoice(modelChoiceValue(model)), model);
    }
    assert.equal(modelFromChoice("chatgpt:whisper"), undefined);
    assert.equal(modelFromChoice("bogus"), undefined);
  });

  it("says what Automatic resolves to now", () => {
    assert.equal(
      automaticSummary(null, { ready: true, model: gpt }, []),
      "Uses GPT-4o Transcribe now",
    );
    assert.equal(
      automaticSummary(null, { ready: false, reason: "off", model: small }, [
        pack(),
      ]),
      "Uses Parakeet TDT 110M now",
    );
    assert.equal(
      automaticSummary(null, undefined, []),
      "Picks the best model you can use",
    );
    // The daemon reports the chosen model, not what Automatic would pick.
    assert.equal(
      automaticSummary(gpt, { ready: true, model: gpt }, []),
      "Picks the best model you can use",
    );
  });

  it("lets the switch turn on only with a usable model", () => {
    const off = { enabled: false };
    assert.deepEqual(dictationSwitch(off, small, [pack()], true), {
      checked: false,
      disabled: true,
    });
    assert.deepEqual(
      dictationSwitch(off, small, [pack({ status: "installed" })], false),
      { checked: false, disabled: false },
    );
    assert.deepEqual(dictationSwitch(off, gpt, [], false), {
      checked: false,
      disabled: true,
    });
    assert.deepEqual(dictationSwitch({ enabled: true }, gpt, [], true), {
      checked: true,
      disabled: false,
    });
    // Download turned it on: it reads as on and can be turned off meanwhile.
    assert.deepEqual(
      dictationSwitch(
        { enabled: true },
        small,
        [pack({ status: "downloading" })],
        false,
      ),
      { checked: true, disabled: false },
    );
  });

  it("asks to connect ChatGPT or download the local model in effect", () => {
    assert.equal(dictationNotice(gpt, [], false)?.kind, "connect");
    assert.equal(dictationNotice(gpt, [], true), undefined);
    assert.equal(dictationNotice(gpt, [], undefined), undefined);
    assert.equal(dictationNotice(small, [pack()], true)?.kind, "download");
    assert.equal(
      dictationNotice(small, [pack({ status: "unsupported" })], true)?.kind,
      "unsupported",
    );
    assert.equal(
      dictationNotice(small, [pack({ status: "installed" })], false),
      undefined,
    );
  });

  it("describes local model rows", () => {
    assert.equal(
      localModelSummary(pack()),
      "Small and fast · 137 MB · ~0.7\u00a0GB RAM while loaded · CC\u2011BY\u20114.0",
    );
    assert.equal(
      localModelSummary(pack({ status: "installed", diskBytes: 140_000_000 })),
      "Installed · 140 MB · ~0.7\u00a0GB RAM while loaded · CC\u2011BY\u20114.0",
    );
    assert.equal(languagesLabel(["en"]), "English");
    assert.equal(languagesLabel(["en", "fr", "de"]), "3 languages");
  });

  it("warns about languages the local model does not cover", () => {
    assert.deepEqual(uncoveredLanguages(["en", "fr"], pack()), ["fr"]);
    assert.deepEqual(
      uncoveredLanguages(["en-gb"], pack({ languages: ["en"] })),
      [],
    );
    assert.deepEqual(uncoveredLanguages(["fr"], undefined), []);
  });

  it("normalizes and deduplicates language codes", () => {
    assert.deepEqual(parseLanguageLines(" EN \nzh-TW\nen\n"), {
      values: ["en", "zh-tw"],
    });
    assert.deepEqual(formatSettingLines(["en", "fr"]), "en\nfr");
    assert.match(parseLanguageLines("english").error ?? "", /ISO-style/);
  });

  it("preserves vocabulary spelling while deduplicating case-insensitively", () => {
    assert.deepEqual(parseVocabularyLines(" Nerve \nCodex CLI\nnerve\n"), {
      values: ["Nerve", "Codex CLI"],
    });
    assert.match(parseVocabularyLines("bad<term").error ?? "", /cannot/);
  });
});

describe("pack list after events", () => {
  const listed = [pack(), pack({ id: "parakeet-tdt-0.6b-v3" })];

  it("keeps a pack state that changed after the list was requested", () => {
    const current = [pack({ status: "downloading", receivedBytes: 10 })];
    assert.deepEqual(
      mergePackList(listed, current, new Set(["parakeet-tdt-110m-en"])).map(
        (item) => [item.id, item.status],
      ),
      [
        ["parakeet-tdt-110m-en", "downloading"],
        ["parakeet-tdt-0.6b-v3", "not_installed"],
      ],
    );
  });

  it("takes the list as is when nothing changed meanwhile", () => {
    const current = [pack({ status: "installed" })];
    assert.deepEqual(mergePackList(listed, current, new Set()), listed);
  });
});
