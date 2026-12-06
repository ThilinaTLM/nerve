import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { adjacentSetupStep, setupStepsForArea } from "./setup-policy.js";

describe("setup guide policy", () => {
  it("opens the project picker before highlighting Browse", () => {
    const steps = setupStepsForArea("open-project");
    assert.deepEqual(
      steps.map((step) => step.targetId),
      ["guide-project-open", "guide-project-browse"],
    );
    assert.equal(steps[0]?.advanceByClickingTarget, true);
  });

  it("ends the provider guide on standard API-key setup", () => {
    const steps = setupStepsForArea("provider");
    assert.deepEqual(
      steps.map((step) => step.id),
      ["provider-subscription", "provider-api-key"],
    );
    assert.deepEqual(steps.at(-1)?.preparation, {
      kind: "settings",
      pageId: "providers",
      sectionId: "api-keys",
    });
  });

  it("guides voice users to a model, then the switch on Settings › Dictation", () => {
    const steps = setupStepsForArea("voice");
    assert.deepEqual(
      steps.map((step) => step.targetId),
      ["setup-dictation-model", "setup-dictation-switch"],
    );
    assert.ok(
      steps.every(
        (step) =>
          step.preparation?.kind === "settings" &&
          step.preparation.pageId === "dictation",
      ),
    );
  });

  it("opens required dialogs when advancing to dialog-backed steps", () => {
    assert.equal(
      setupStepsForArea("scoped-models")[0]?.advanceByClickingTarget,
      true,
    );
  });

  it("ends each configuration guide at its most likely action", () => {
    assert.equal(
      setupStepsForArea("voice").at(-1)?.targetId,
      "setup-dictation-switch",
    );
    assert.equal(
      setupStepsForArea("scoped-models").at(-1)?.targetId,
      "setup-scoped-models-list",
    );
    assert.equal(
      setupStepsForArea("agent-defaults").at(-1)?.targetId,
      "setup-agent-profiles",
    );
  });

  it("clamps coach navigation to its sequence", () => {
    assert.equal(adjacentSetupStep(0, 3, -1), 0);
    assert.equal(adjacentSetupStep(1, 3, 1), 2);
    assert.equal(adjacentSetupStep(2, 3, 1), 2);
  });
});
