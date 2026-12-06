import type { DictationState } from "@nervekit/contracts/transcription";

/**
 * Why the mic opens Settings › Dictation instead of recording, as its title;
 * undefined when it can record. While the state is unknown (not loaded yet)
 * the mic records and the daemon answers.
 */
export function dictationSetupTitle(
  dictation: DictationState | undefined,
): string | undefined {
  if (!dictation || dictation.ready) return undefined;
  switch (dictation.reason) {
    case "chatgpt_not_connected":
      return "Connect ChatGPT for dictation";
    case "model_downloading":
      return "Dictation model is downloading";
    case "off":
    case "model_not_installed":
    case "unsupported_platform":
      return "Set up dictation";
  }
}
