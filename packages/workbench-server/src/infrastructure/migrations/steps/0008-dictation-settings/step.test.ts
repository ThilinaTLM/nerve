import assert from "node:assert/strict";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { storagePaths } from "../../../storage-bootstrap/paths.js";
import { createStepContext } from "../../framework/context.js";
import step from "./step.js";

function setup(t: { after(fn: () => void): void }, ui: string | undefined) {
  const home = mkdtempSync(join(tmpdir(), "nerve-0008-"));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const paths = storagePaths(home);
  mkdirSync(paths.configPath, { recursive: true });
  if (ui !== undefined) writeFileSync(paths.uiConfigPath, ui);
  const { context } = createStepContext(
    paths,
    "0008-dictation-settings",
    "Dictation settings",
    () => {},
  );
  const read = () => JSON.parse(readFileSync(paths.uiConfigPath, "utf8"));
  return { context, paths, read };
}

const ui = (model: unknown) =>
  JSON.stringify({
    version: 1,
    transcription: { model, languages: ["en"], vocabulary: ["Nerve"] },
    speech: { enabled: true },
  });

void test("the old default becomes Automatic and other fields stay", async (t) => {
  const { context, read } = setup(t, ui("gpt-4o-transcribe"));
  await step.run(context);
  assert.deepEqual(read().transcription, {
    model: null,
    languages: ["en"],
    vocabulary: ["Nerve"],
  });
  assert.deepEqual(read().speech, { enabled: true });
  await step.verify?.(context);
});

void test("other ChatGPT models keep their choice, tagged by provider", async (t) => {
  for (const id of ["gpt-transcribe", "gpt-4o-mini-transcribe"]) {
    const { context, read } = setup(t, ui(id));
    await step.run(context);
    assert.deepEqual(read().transcription.model, { provider: "chatgpt", id });
    assert.equal("enabled" in read().transcription, false);
  }
});

void test("converted, missing and unreadable files are left alone; a second run changes nothing", async (t) => {
  const converted = setup(
    t,
    ui({ provider: "local", pack: "parakeet-tdt-110m-en" }),
  );
  const before = readFileSync(converted.paths.uiConfigPath, "utf8");
  await step.run(converted.context);
  assert.equal(readFileSync(converted.paths.uiConfigPath, "utf8"), before);

  await step.run(setup(t, undefined).context);
  const broken = setup(t, "{ not json");
  await step.run(broken.context);
  assert.equal(readFileSync(broken.paths.uiConfigPath, "utf8"), "{ not json");
  await step.verify?.(broken.context);
});

void test("an unknown model id resets to Automatic", async (t) => {
  const { context, read } = setup(t, ui("whisper-9"));
  await step.run(context);
  assert.equal(read().transcription.model, null);
});
