import assert from "node:assert/strict";
import test from "node:test";
import { productionAdmissionFixture } from "../permissions/execution-admission/production-admission-fixture.js";
import { listAvailableModels } from "@nervekit/harness/models";
import { createConversationView } from "./conversation-view.js";

void test(
  "describe, tools and explain report this conversation's rule set, tool names and decisions",
  { skip: process.platform === "win32" },
  async (t) => {
    const f = await productionAdmissionFixture(t);
    await f.save({ permissionRuleSetId: "read_only" });
    const service = f.runtime.agentConfiguration;
    const builtin = listAvailableModels().find(
      (model) => model.provider === "anthropic",
    )!;
    const defaults = await service.loadCreation({ scope: "user" });
    if (defaults.status === "unavailable") throw new Error("unavailable");
    await service.saveCreation(
      { scope: "user" },
      {
        expectedRevision: defaults.value.revision,
        expectedDigest: defaults.value.digest,
        changes: {
          scopedModels: [
            { provider: "openai", modelId: "gpt" },
            { provider: "custom", modelId: "gone" },
            { provider: builtin.provider, modelId: builtin.modelId },
          ],
        },
        resets: [],
      },
    );
    const view = createConversationView({
      agentConfiguration: f.runtime.agentConfiguration,
      policy: f.runtime.admissionPolicy,
      home: f.home,
      conversationId: "c",
      projectDirectory: f.project,
      cwd: f.project,
      customModels: () => [
        {
          provider: "openai",
          modelId: "gpt",
          name: "GPT",
          reasoning: true,
          supportedThinkingLevels: ["off", "high"],
          input: ["text", "image"],
          contextWindow: 400_000,
          maxTokens: 128_000,
        },
      ],
    });

    const described = await view.describe();
    assert.equal(described.ruleSet?.id, "read_only");
    assert.equal(described.projectDirectory, f.project);
    // Only the user's scoped models, with capabilities when the catalog knows them.
    assert.deepEqual(described.scopedModels, [
      {
        provider: "openai",
        modelId: "gpt",
        name: "GPT",
        input: ["text", "image"],
        contextWindow: 400_000,
        maxOutputTokens: 128_000,
        reasoningLevels: ["off", "high"],
      },
      { provider: "custom", modelId: "gone" },
      {
        provider: builtin.provider,
        modelId: builtin.modelId,
        name: builtin.name,
        input: builtin.input,
        contextWindow: builtin.contextWindow,
        maxOutputTokens: builtin.maxOutputTokens,
        reasoningLevels: builtin.supportedThinkingLevels,
      },
    ]);
    assert.ok(builtin.contextWindow > 0);

    const { tools } = await view.tools();
    const bash = tools.find((tool) => tool.name === "bash");
    assert.deepEqual(bash?.groups, ["shell"]);
    assert.deepEqual(bash?.primaryArguments, ["command"]);

    const write = await view.explain({
      tool: "write",
      args: { path: "a.txt", content: "x" },
    });
    assert.equal(write.decision, "deny");
    assert.equal((write as { ruleSetId?: string }).ruleSetId, "read_only");
    assert.equal(
      (await view.explain({ tool: "read", args: { path: "a.txt" } })).decision,
      "allow",
    );
    await assert.rejects(
      view.explain({ tool: "Bash", args: { command: "ls" } }),
      /case-sensitive\. Use "bash"/,
    );
  },
);
