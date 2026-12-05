import { archive, speech } from "@nervekit/native";
import type { ExtractEntryOptions } from "../packs/pack.service.js";

/** The `speech` façade of `@nervekit/native`, as the engine adapter uses it. */
export const nativeSpeech = {
  isAvailable: (): boolean => speech.isAvailable(),
  loadKokoroEngine: speech.loadKokoroEngine,
};

export function extractArchiveEntry(
  options: ExtractEntryOptions,
): Promise<{ bytes: number }> {
  return archive.extractEntry(options);
}
