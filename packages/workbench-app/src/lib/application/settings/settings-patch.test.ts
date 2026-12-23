import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { mergeSettingsPatch } from "./settings-patch";

describe("mergeSettingsPatch", () => {
  it("keeps both of two quick edits in one group", () => {
    assert.deepEqual(
      mergeSettingsPatch(
        { transcription: { languages: ["en"] }, logging: { level: "warn" } },
        {
          transcription: { vocabulary: ["Nerve"] },
          logging: { retentionDays: 7 },
        },
      ),
      {
        transcription: { languages: ["en"], vocabulary: ["Nerve"] },
        logging: { level: "warn", retentionDays: 7 },
      },
    );
  });

  it("replaces lists and selected models with the newer value", () => {
    assert.deepEqual(
      mergeSettingsPatch(
        {
          transcription: {
            languages: ["en", "de"],
            model: { kind: "local", modelId: "a" },
          },
        } as never,
        { transcription: { languages: [], model: null } },
      ),
      { transcription: { languages: [], model: null } },
    );
  });
});
