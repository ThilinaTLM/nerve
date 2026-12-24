// Prints what the reference's model resolution makes of the custom models given on stdin,
// for `catalog_differential.rs`. Run with the reference worktree as the only argument.
import { readFileSync } from "node:fs";
import { join } from "node:path";

const source = join(process.argv[2]!, "packages/harness/src/models/resolution.ts");
const { clampAgentThinkingLevel, listAvailableModels, resolveAgentModel } =
  await import(source);

const custom = JSON.parse(readFileSync(0, "utf8"));
const levels = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];
const list = listAvailableModels(custom);
const models = list.map((entry: { provider: string; modelId: string }) => ({
  model: resolveAgentModel(entry, custom),
  clamps: levels.map((level) => clampAgentThinkingLevel(entry, level, custom)),
}));
process.stdout.write(JSON.stringify({ list, models }));
