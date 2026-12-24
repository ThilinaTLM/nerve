import assert from "node:assert/strict";
import { test } from "node:test";
import { providerEnvVarName } from "../../../src/domains/auth/auth-manager.js";

test("the variable shown for Google is the one pi-ai reads", () => {
  assert.equal(providerEnvVarName("google"), "GEMINI_API_KEY");
});
