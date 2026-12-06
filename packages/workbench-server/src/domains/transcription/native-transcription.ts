import { transcription } from "@nervekit/native";

/** The `transcription` façade of `@nervekit/native`, as the engine adapter uses it. */
export const nativeTranscription = {
  isAvailable: (): boolean => transcription.isAvailable(),
  loadParakeetEngine: transcription.loadParakeetEngine,
};
