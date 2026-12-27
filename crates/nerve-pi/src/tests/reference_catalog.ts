// Writes `fixtures/reference_catalog.json.gz`, what the reference's model resolution makes of
// its catalog and a set of custom models, for `catalog_differential.rs`. Regenerate when
// the pinned pi-ai changes:
//   tsx crates/nerve-pi/src/tests/reference_catalog.ts <reference worktree>
import { writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const reference = resolve(process.argv[2]!, "packages");
const { clampAgentThinkingLevel, listAvailableModels, resolveAgentModel } =
  await import(join(reference, "harness/src/models/resolution.ts"));
const { ProviderCatalogStore } = await import(
  join(
    reference,
    "workbench-server/src/domains/providers/provider-catalog.store.ts",
  )
);

const cost = {
  input: 1,
  output: 2,
  cacheRead: 0.1,
  cacheWrite: 0.2,
  tiers: [
    {
      inputTokensAbove: 272_000,
      input: 2,
      output: 3,
      cacheRead: 0.2,
      cacheWrite: 0.4,
    },
  ],
};
const model = (provider: string, modelId: string, reasoning: boolean) => ({
  provider,
  modelId,
  name: modelId,
  reasoning,
  supportedThinkingLevels: ["off"],
  input: ["text"],
  cost,
  contextWindow: 1000,
  maxTokens: 100,
});
const inherited = (provider: string, modelId: string) => ({
  ...model(provider, modelId, true),
  supportedThinkingLevels: ["off", "high"],
  input: ["text", "image"],
  contextWindow: 5,
  maxTokens: 6,
});

/** Custom entries that take every branch of `toPiModel`. */
const providers = {
  providers: [
    {
      id: "local",
      api: "openai-completions",
      baseUrl: "http://local/v1",
      headers: { "x-provider": { value: "1" } },
      compat: { supportsStore: true },
    },
  ],
  models: [
    {
      ...model("local", "levels", true),
      supportedThinkingLevels: ["off", "low", "xhigh"],
    },
    {
      ...model("local", "mapped", true),
      supportedThinkingLevels: ["high", "max"],
      thinkingLevelMap: { high: "hard", max: null, low: "l" },
    },
    {
      ...model("local", "advanced", false),
      samplingParams: { temperature: 0.4, top_k: 20 },
      headers: { "x-b": { value: "2" }, "x-a": { value: "3" } },
      compat: { supportsStore: false },
    },
    model("local", "plain", false),
    // Built-in providers: the template supplies the connection.
    inherited("openai", "not-in-the-catalog"),
    inherited("anthropic", "also-new"),
    model("openrouter", "openai/gpt-5", false),
    // Unusable: an unknown provider without a connection.
    model("nowhere", "x", false),
  ],
};

type Headers = Record<string, { value: string }>;
const literal = <T extends object>(entry: T) => {
  const { headers } = entry as { headers?: Headers };
  return headers
    ? {
        ...entry,
        headers: Object.fromEntries(
          Object.entries(headers).map(([name, source]) => [name, source.value]),
        ),
      }
    : entry;
};
const custom = ProviderCatalogStore.prototype.resolvedModels.call({
  catalog: {
    providers: providers.providers.map(literal),
    models: providers.models.map(literal),
  },
});

const levels = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];
const list = listAvailableModels(custom);
const models = list.map((entry: { provider: string; modelId: string }) => ({
  model: resolveAgentModel(entry, custom),
  clamps: levels.map((level) => clampAgentThinkingLevel(entry, level, custom)),
}));
writeFileSync(
  join(import.meta.dirname, "fixtures/reference_catalog.json.gz"),
  gzipSync(JSON.stringify({ providers, list, models }), { level: 9 }),
);
