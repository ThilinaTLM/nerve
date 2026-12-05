export interface KokoroEngineOptions {
  /** Absolute path to libonnxruntime.so / .dylib / onnxruntime.dll. Fixed for the life of the process. */
  runtimeLibraryPath: string;
  /** Absolute path to the Kokoro .onnx file. */
  modelPath: string;
  /** Absolute folder with `<voiceId>.bin` files (raw f32, shape [N, 1, 256]). */
  voicesDir: string;
  /** ONNX Runtime intra-op threads. Defaults to min(4, ceil(cores / 2)). */
  threads?: number;
  /** Aborting cancels a load that has not reached the model yet. */
  signal?: AbortSignal;
}

export interface SynthesizeOptions {
  /** Plain English prose, at most 4,000 characters. */
  text: string;
  /** Voice id, e.g. `af_heart`; `b*` voices use British pronunciation. */
  voice: string;
  /** 0.25 to 4. */
  speed: number;
  /** Aborting stops synthesis before the next chunk and rejects. */
  signal?: AbortSignal;
}

export interface SynthesizedAudio {
  sampleRate: number;
  samples: Int16Array;
}

export interface KokoroEngine {
  /**
   * One call is one sentence or short passage. Passages over Kokoro's 510-token
   * limit are split internally. Rejects on an unknown voice. One synthesis at a
   * time per engine: a concurrent call rejects as busy.
   */
  synthesize(options: SynthesizeOptions): Promise<SynthesizedAudio>;
  /** Cancels a running synthesis and frees the session off the Node thread; later calls reject. */
  close(): Promise<void>;
}
