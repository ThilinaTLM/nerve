import assert from "node:assert/strict";
import test from "node:test";
import type { GetAgentConfigurationResult } from "@nervekit/contracts/agent-configuration";
import type { TrustState } from "@nervekit/contracts/core";
import { readHeldUserSettings } from "./held-user-settings";

const inEffect = { permissionRuleSetId: "read-only" };
function api(trust: TrustState, status = "available") {
  const asked: string[] = [];
  return {
    asked,
    reviewState: async () => {
      asked.push("review");
      return trust;
    },
    projectDocument: async (projectId: string) => {
      asked.push(projectId);
      return {
        status,
        inherited: inEffect,
      } as unknown as GetAgentConfigurationResult;
    },
  };
}

test("a trusted or missing user file is shown as it is", async () => {
  const trusted = api("trusted");
  assert.equal(await readHeldUserSettings("d", "p", trusted), undefined);
  assert.deepEqual(trusted.asked, ["review"]);
  const missing = api("needs_review");
  assert.equal(await readHeldUserSettings("missing", "p", missing), undefined);
  assert.deepEqual(missing.asked, []);
});

test("a held user file shows what a project inherits", async () => {
  for (const trust of ["needs_review", "declined"] as const)
    assert.deepEqual(await readHeldUserSettings("d", "p", api(trust)), {
      trust,
      settings: inEffect,
    });
});

test("without a readable project the values in effect are unknown", async () => {
  assert.deepEqual(
    await readHeldUserSettings("d", undefined, api("declined")),
    { trust: "declined" },
  );
  assert.deepEqual(
    await readHeldUserSettings("d", "p", api("declined", "unavailable")),
    { trust: "declined", settings: undefined },
  );
});
