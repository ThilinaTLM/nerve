import assert from "node:assert/strict";
import { it } from "node:test";
import type { ModelInfo } from "@nervekit/contracts/models";
import { scopedModelGroups } from "./scoped-models";

const model = (provider: string, modelId: string, name: string) =>
  ({ provider, modelId, name }) as ModelInfo;

it("groups scoped models by provider in catalog order, gone ones last", () => {
  const available = [
    model("openai", "gpt-6", "GPT-6"),
    model("anthropic", "opus", "Claude Opus"),
    model("anthropic", "haiku", "Claude Haiku"),
    model("anthropic", "sonnet", "Claude Sonnet"),
  ];
  const groups = scopedModelGroups(
    [
      { provider: "openai", modelId: "gpt-6" },
      { provider: "anthropic", modelId: "opus" },
      { provider: "google", modelId: "old" },
      { provider: "anthropic", modelId: "haiku" },
    ],
    available,
  );
  assert.deepEqual(
    groups.map((group) => [
      group.label,
      group.rows.map((row) => row.selection.modelId),
    ]),
    [
      ["Anthropic", ["haiku", "opus"]],
      ["OpenAI", ["gpt-6"]],
      ["No longer available", ["old"]],
    ],
  );
});
