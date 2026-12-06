import { existsSync, lstatSync, readFileSync } from "node:fs";
import { defineStep, type StepContext } from "../../framework/step.js";

/**
 * Local dictation: `transcription.model` in `config/ui.json` was one ChatGPT model id and is now
 * `null` (Automatic) or a provider-tagged selection. The old default `gpt-4o-transcribe` becomes
 * `null`; the other ChatGPT models become `{ provider: "chatgpt", id }`. `transcription.enabled` is
 * left unset, which reads as off: dictation is switched on again in Settings. A file that is not
 * readable JSON stays as it is for Settings Health. The shapes are frozen copies.
 */

type Json = Record<string, unknown>;

const OLD_DEFAULT = "gpt-4o-transcribe";
const OTHER_CHATGPT_MODELS = ["gpt-transcribe", "gpt-4o-mini-transcribe"];

const isRecord = (value: unknown): value is Json =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/** The converted model, or undefined when the stored value needs no conversion. */
function convertModel(
  model: unknown,
): { value: Json | null; unknown?: boolean } | undefined {
  if (typeof model !== "string") return undefined;
  if (model === OLD_DEFAULT) return { value: null };
  if (OTHER_CHATGPT_MODELS.includes(model)) {
    return { value: { provider: "chatgpt", id: model } };
  }
  return { value: null, unknown: true };
}

function readUi(context: StepContext): Json | undefined {
  const path = context.paths.uiConfigPath;
  if (!existsSync(path)) return undefined;
  const stat = lstatSync(path);
  if (stat.isSymbolicLink() || !stat.isFile()) return undefined;
  try {
    const parsed: unknown = JSON.parse(readFileSync(path, "utf8"));
    return isRecord(parsed) ? parsed : undefined;
  } catch {
    return undefined;
  }
}

export default defineStep({
  id: "0008-dictation-settings",
  description: "Allow local models for dictation",
  ownedPaths: (context) => [context.paths.uiConfigPath],
  async run(context) {
    const ui = readUi(context);
    if (!ui || !isRecord(ui.transcription)) return;
    const converted = convertModel(ui.transcription.model);
    if (!converted) return;
    if (converted.unknown)
      context.loss("unknown dictation model reset to Automatic");
    context.fs.write(
      context.paths.uiConfigPath,
      `${JSON.stringify(
        {
          ...ui,
          transcription: { ...ui.transcription, model: converted.value },
        },
        null,
        2,
      )}\n`,
    );
  },
  async verify(context) {
    const ui = readUi(context);
    if (
      isRecord(ui?.transcription) &&
      typeof ui.transcription.model === "string"
    ) {
      throw new Error("The dictation model setting was not upgraded");
    }
  },
});
