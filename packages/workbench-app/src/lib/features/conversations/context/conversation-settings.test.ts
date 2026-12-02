import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  autoCompactionThreshold,
  compactionDraftError,
  compactionDetail,
  compactionSummary,
  compactionsEqual,
  INSTRUCTIONS_MAX_BYTES,
  instructionsOverLimit,
  instructionsPatch,
} from "./conversation-settings";

const base = {
  auto: true,
  profile: "balanced" as const,
  customTriggerPercent: 80,
};

describe("compaction", () => {
  it("summarizes profiles, custom thresholds and off", () => {
    assert.equal(compactionSummary(base), "Balanced");
    assert.equal(compactionSummary({ ...base, auto: false }), "Off");
    assert.equal(
      compactionSummary({
        ...base,
        profile: "custom",
        customTriggerPercent: 75,
      }),
      "Custom · 75%",
    );
    assert.equal(
      compactionSummary({ ...base, triggerTokenLimit: 400_000 }),
      "Balanced · 400k",
    );
  });

  it("triggers at the percent or the token limit, whichever comes first", () => {
    const limited = { ...base, triggerTokenLimit: 400_000 };
    assert.equal(autoCompactionThreshold(limited, 1_000_000), 400_000);
    assert.equal(autoCompactionThreshold(limited, 200_000), 160_000);
    assert.equal(autoCompactionThreshold(base, 1_000_000), 800_000);
    assert.equal(
      autoCompactionThreshold({ ...limited, auto: false }, 1_000_000),
      undefined,
    );
    assert.equal(autoCompactionThreshold(limited, 0), undefined);
  });

  it("describes what the effective setting does", () => {
    assert.equal(
      compactionDetail(base),
      "Compact at 80% and retain about 10,000 recent tokens",
    );
    assert.equal(
      compactionDetail({
        ...base,
        profile: "custom",
        customTriggerPercent: 75,
      }),
      "Compact at 75% and retain about 10,000 recent tokens",
    );
    assert.equal(
      compactionDetail({ ...base, triggerTokenLimit: 400_000 }),
      "Compact at 80% or 400k tokens, whichever comes first, and retain about 10,000 recent tokens",
    );
    assert.equal(
      compactionDetail({ ...base, auto: false }),
      "Auto-compaction is off",
    );
  });

  it("validates custom bounds and compares drafts", () => {
    assert.equal(compactionDraftError(base), undefined);
    assert.match(
      compactionDraftError({ ...base, customTriggerPercent: 95 }) ?? "",
      /Compact at/,
    );
    assert.match(
      compactionDraftError({ ...base, triggerTokenLimit: 5_000 }) ?? "",
      /Token limit/,
    );
    assert.equal(compactionsEqual(base, { ...base }), true);
    assert.equal(
      compactionsEqual(base, { ...base, triggerTokenLimit: null }),
      true,
    );
    assert.equal(
      compactionsEqual(base, { ...base, triggerTokenLimit: 400_000 }),
      false,
    );
    assert.equal(compactionsEqual(base, { ...base, auto: false }), false);
  });
});

describe("instructions", () => {
  it("clears blank text", () => {
    assert.equal(instructionsPatch("   "), null);
    assert.equal(instructionsPatch("x"), "x");
  });

  it("counts UTF-8 bytes against the limit", () => {
    assert.equal(
      instructionsOverLimit("a".repeat(INSTRUCTIONS_MAX_BYTES)),
      false,
    );
    assert.equal(
      instructionsOverLimit("é".repeat(INSTRUCTIONS_MAX_BYTES / 2 + 1)),
      true,
    );
  });
});
