import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { toolCallSchema } from "@nervekit/contracts/core";
import { registerAgentScriptedProvider } from "@nervekit/harness/models";
import { executeEdit } from "@nervekit/tools/execution";
import { ConversationCore } from "../core.js";
import { createDelegationTools } from "../delegation/delegation-tools.js";
import {
  allTools,
  createConversation,
  options,
  waitUntil,
} from "../runtime/lifecycle-test-helpers.js";
import { openCoreStorage } from "../storage/core-storage.js";

for (const toolName of ["edit", "subagent_prompt"] as const) {
  test(`failed ${toolName} keeps structured details in its durable result`, async (t) => {
    const directory = await mkdtemp(join(tmpdir(), "nerve-failed-details-"));
    t.after(() => rm(directory, { recursive: true, force: true }));
    const database = join(directory, "core.sqlite");
    const path = join(directory, "target.txt");
    await writeFile(path, "original\n");
    const provider = registerAgentScriptedProvider({
      provider: `failed-details-${randomUUID()}`,
      model: "test",
      steps: [
        {
          type: "toolCalls",
          calls: [
            {
              id: "provider_failed",
              name: toolName,
              args:
                toolName === "edit"
                  ? {
                      path,
                      edits: [{ oldText: "missing", newText: "replacement" }],
                    }
                  : {
                      assignments: [
                        { name: "worker", profile: "missing", prompt: "Help" },
                      ],
                    },
            },
          ],
        },
        { type: "waitForAbort" },
      ],
    });
    t.after(() => provider.unregister());
    let thrownMessage = "";
    const config = options(
      directory,
      database,
      {
        resolve: async () => {
          const model = provider.getModel("test");
          assert.ok(model);
          return { model };
        },
      },
      {
        execute: async ({ args }) => {
          try {
            return {
              kind: "completed",
              result: await executeEdit(args as Record<string, unknown>, {
                cwd: directory,
              }),
            };
          } catch (error) {
            assert.ok(error instanceof Error);
            thrownMessage = error.message;
            throw error;
          }
        },
        isReplaySafe: () => false,
      },
    );
    config.permissions.prepareAdmission = async (input) => ({
      check: () => ({
        kind: "policy",
        supervision: { decision: "allow", suggestedRules: [], authority: null },
        evidence: {
          binding: {
            toolCallId: input.toolCallId,
            toolName: input.toolName,
            argumentsDigest: "a".repeat(64),
            executionTargetDigest: "b".repeat(64),
            policyAuthorityDigest: "c".repeat(64),
          },
          requestGenerations: {},
          policyGenerations: {},
        },
      }),
    });
    config.toolHost.prepareExecution = async (input) => ({
      args: input.args,
      cwd: input.cwd,
      target: { cwd: input.cwd },
      dispatch: () => config.toolHost.execute(input),
    });
    const core = new ConversationCore(config);
    for (const handler of createDelegationTools(core, {
      usableProfiles: async () => ["developer"],
      resolveProfile: async () => {
        throw new Error('Unknown profile "missing"');
      },
    })) {
      core.registerCoreTool({
        ...handler,
        execute: async (call, ctx) => {
          try {
            return await handler.execute(call, ctx);
          } catch (error) {
            assert.ok(error instanceof Error);
            thrownMessage = error.message;
            throw error;
          }
        },
      });
    }
    let closed = false;
    try {
      await core.start();
      await createConversation(core, "conv_failed");
      core.submitInput({
        conversationId: "conv_failed",
        inputId: "input_failed",
        text: "Use tool",
        source: "user",
      });
      await waitUntil(() =>
        core
          .getEventsSince("conv_failed", 0)
          .some((event) => event.type === "tool_call_response"),
      );
      const response = config.storage.events
        .since("conv_failed", 0)
        .find((event) => event.type === "tool_call_response")!;
      assert.equal(response.type, "tool_call_response");
      if (response.type !== "tool_call_response")
        assert.fail("Missing response");
      assert.equal(response.payload.outcome, "failed");
      const preview = response.payload.userProjection.resultPreview as {
        content: string;
        details: Record<string, unknown>;
      };
      assert.equal(preview.content, thrownMessage);
      assert.deepEqual(response.payload.agentProjection, [
        {
          type: "text",
          // The projector drops a tool name the reason repeats.
          text: `${toolName}: ${thrownMessage.replace(`${toolName} `, "")}`,
        },
      ]);
      if (toolName === "edit") {
        assert.equal(preview.details.appliedCount, 0);
        assert.deepEqual(preview.details.operations, [
          {
            index: 0,
            type: "replace_text",
            source: "edits",
            sourceIndex: 0,
            status: "failed",
            error: thrownMessage,
          },
        ]);
        assert.equal(await readFile(path, "utf8"), "original\n");
      } else {
        const assignments = preview.details.assignments as {
          name: string;
          profile: string;
          disposition: string;
          reason: string;
        }[];
        assert.equal(assignments.length, 1);
        assert.equal(assignments[0].name, "worker");
        assert.equal(assignments[0].profile, "missing");
        assert.equal(assignments[0].disposition, "rejected");
        assert.match(assignments[0].reason, /Unknown profile "missing"/);
      }
      const payloadAsset = config.storage.assets
        .list("conv_failed")
        .find((asset) => asset.category === "payload")!;
      const complete = JSON.parse(
        await readFile(join(directory, payloadAsset.logicalPath), "utf8"),
      ) as { content: string; details: Record<string, unknown> };
      assert.equal(complete.content, thrownMessage);
      assert.deepEqual(
        toolName === "edit"
          ? complete.details.operations
          : complete.details.assignments,
        toolName === "edit"
          ? preview.details.operations
          : preview.details.assignments,
      );
      await core.close();
      closed = true;
      const reloaded = openCoreStorage(database);
      try {
        const stored = reloaded.events
          .since("conv_failed", 0)
          .find((event) => event.id === response.id);
        assert.deepEqual(stored, response);
      } finally {
        reloaded.close();
      }
    } finally {
      if (!closed) await core.close();
    }
  });
}

test("a model call to a tool its request did not offer fails without executing", async (t) => {
  const directory = await mkdtemp(join(tmpdir(), "nerve-unoffered-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const provider = registerAgentScriptedProvider({
    provider: `unoffered-${randomUUID()}`,
    model: "test",
    steps: [
      {
        type: "toolCalls",
        calls: [
          {
            id: "provider_unoffered",
            name: "web_fetch",
            args: { url: "https://example.com" },
          },
        ],
      },
      { type: "waitForAbort" },
    ],
  });
  t.after(() => provider.unregister());
  let executed = false;
  const config = options(
    directory,
    join(directory, "core.sqlite"),
    {
      resolve: async () => {
        const model = provider.getModel("test");
        assert.ok(model);
        return { model };
      },
    },
    {
      execute: async () => {
        executed = true;
        return { kind: "completed", result: { content: "fetched" } };
      },
      isReplaySafe: () => false,
    },
  );
  // web_fetch is disabled for this conversation, so the request does not offer it.
  config.turnResources.prepare = async (input) => ({
    systemPrompt: "Test",
    tools: allTools(input).filter((tool) => tool.name !== "web_fetch"),
  });
  const core = new ConversationCore(config);
  try {
    await core.start();
    await createConversation(core, "conv_unoffered");
    core.submitInput({
      conversationId: "conv_unoffered",
      inputId: "input_unoffered",
      text: "Fetch it",
      source: "user",
    });
    await waitUntil(() =>
      core
        .getEventsSince("conv_unoffered", 0)
        .some((event) => event.type === "tool_call_response"),
    );
    const response = config.storage.events
      .since("conv_unoffered", 0)
      .find((event) => event.type === "tool_call_response");
    if (response?.type !== "tool_call_response")
      assert.fail("Missing response");
    assert.equal(response.payload.outcome, "failed");
    assert.match(
      JSON.stringify(response.payload.agentProjection),
      /web_fetch: not available in this conversation/,
    );
    assert.equal(executed, false);
  } finally {
    await core.close();
  }
});

test("a call to a tool that was not offered stays refused after a crash", async (t) => {
  const directory = await mkdtemp(join(tmpdir(), "nerve-unoffered-crash-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const provider = registerAgentScriptedProvider({
    provider: `unoffered-crash-${randomUUID()}`,
    model: "test",
    steps: [
      {
        type: "toolCalls",
        calls: [
          {
            id: "provider_unoffered",
            name: "web_fetch",
            args: { url: "https://example.com" },
          },
        ],
      },
    ],
  });
  t.after(() => provider.unregister());
  let executed = false;
  const config = () => {
    const result = options(
      directory,
      join(directory, "core.sqlite"),
      { resolve: async () => ({ model: provider.getModel("test")! }) },
      {
        execute: async () => {
          executed = true;
          return { kind: "completed", result: { content: "fetched" } };
        },
        isReplaySafe: () => false,
      },
    );
    result.turnResources.prepare = async (input) => ({
      systemPrompt: "Test",
      tools: allTools(input).filter((tool) => tool.name !== "web_fetch"),
    });
    return result;
  };
  const first = new ConversationCore(config());
  // The failure never reaches disk: the crash window.
  first.assets.write = () => new Promise<never>(() => {});
  await first.start();
  await createConversation(first, "conv_unoffered");
  first.submitInput({
    conversationId: "conv_unoffered",
    inputId: "input_unoffered",
    text: "Fetch it",
    source: "user",
  });
  await waitUntil(
    () => first.getSnapshot("conv_unoffered").toolCalls.length === 1,
  );
  const [row] = first.getSnapshot("conv_unoffered").toolCalls;
  assert.ok(toolCallSchema.safeParse(row).success);

  const restarted = config();
  const second = new ConversationCore(restarted);
  t.after(() => second.close());
  await second.start();
  assert.equal(executed, false);
  const response = restarted.storage.events
    .since("conv_unoffered", 0)
    .find((event) => event.type === "tool_call_response");
  if (response?.type !== "tool_call_response") assert.fail("Missing response");
  assert.equal(response.payload.outcome, "failed");
  assert.equal(response.payload.supervision, null);
  assert.match(
    JSON.stringify(response.payload.agentProjection),
    /web_fetch: not available in this conversation/,
  );
});
