// The reference's stream of one request, for `live.rs`. The API key comes in
// NERVE_LIVE_KEY and is never printed. Argument: the reference worktree.
import { readFileSync } from "node:fs";
import { join } from "node:path";

const root = join(process.argv[2]!, "packages/harness/src/models");
const { resolveAgentModel } = await import(join(root, "resolution.ts"));
const { streamSimpleWithModel } = await import(
  join(root, "model-streaming.ts")
);

const { provider, modelId, context, maxTokens } = JSON.parse(
  readFileSync(0, "utf8"),
);
const model = resolveAgentModel({ provider, modelId });
const stream = streamSimpleWithModel(model, context, {
  apiKey: process.env.NERVE_LIVE_KEY,
  maxTokens,
});
const events = [];
for await (const event of stream) events.push(event.type);
const message = await stream.result();
process.stdout.write(JSON.stringify({ model, events, message }));
