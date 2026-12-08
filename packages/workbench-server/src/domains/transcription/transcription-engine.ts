import type { NormalizedAudioMime } from "./audio-input.js";

/** An uploaded clip that passed the shared size, type and duration checks. */
export interface TranscriptionAudio {
  data: Uint8Array;
  format: NormalizedAudioMime;
  durationMs: number;
}

export interface TranscriptionContext {
  /** Languages the user expects (BCP 47 style codes); may be empty. */
  languages: readonly string[];
  /** Terms the transcript should spell exactly. */
  vocabulary: readonly string[];
  signal?: AbortSignal;
}

/**
 * Port to a speech-to-text engine: ChatGPT's endpoint, or a model on this
 * computer. One clip in, its text out; the route and limits stay the same.
 */
export interface TranscriptionEngine {
  transcribe(
    audio: TranscriptionAudio,
    context: TranscriptionContext,
  ): Promise<TranscriptionResult>;
}

export interface TranscriptionResult {
  text: string;
  /** The engine's output before vocabulary correction, when the engine corrects it (local models). */
  rawText?: string;
}
