import { test } from "node:test";
import assert from "node:assert/strict";
import {
  defaultUiConfig,
  uiConfigSchema,
} from "../../src/domains/settings/home-configuration.js";

void test("speech settings saved before `highlight` existed highlight while reading", () => {
  const oldSpeech: Partial<typeof defaultUiConfig.speech> = {
    ...defaultUiConfig.speech,
  };
  delete oldSpeech.highlight;
  const parsed = uiConfigSchema.parse({
    ...defaultUiConfig,
    speech: { ...oldSpeech, enabled: true },
  });
  assert.equal(parsed.speech.highlight, true);
  assert.equal(parsed.speech.enabled, true);

  const off = uiConfigSchema.parse({
    ...defaultUiConfig,
    speech: { ...defaultUiConfig.speech, highlight: false },
  });
  assert.equal(off.speech.highlight, false);
});
