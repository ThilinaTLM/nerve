export interface SpeechChunk {
  sampleRate: number;
  /** Mono signed 16-bit PCM of one sentence. */
  samples: Int16Array;
  /** `[start, end)` character range of the request text this chunk speaks. */
  start?: number;
  end?: number;
}

export interface SpeechSynthesisOptions {
  voice: string;
  speed: number;
  signal?: AbortSignal;
}

/**
 * Port to a text-to-speech engine. One implementation today (local Kokoro);
 * a user-run speech server would be another without touching the route.
 */
export interface SpeechEngine {
  /** Loads the model; idempotent. */
  load(signal?: AbortSignal): Promise<void>;
  /** Yields one chunk per sentence as it is synthesized. Stops between sentences on abort. */
  synthesize(
    text: string,
    options: SpeechSynthesisOptions,
  ): AsyncIterable<SpeechChunk>;
  /** Frees the model; a later `load` starts again. */
  unload(): Promise<void>;
}

/** What the service knows about the engine selected in settings, resolved from installed packs. */
export interface ResolvedLocalEngine {
  packId: string;
  sampleRate: number;
  voices: readonly string[];
  defaultVoice: string;
  runtimeLibraryPath: string;
  modelPath: string;
  voicesDir: string;
}
