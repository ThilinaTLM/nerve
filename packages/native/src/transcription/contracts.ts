export interface ParakeetEngineOptions {
  /** Absolute path to libonnxruntime.so / .dylib / onnxruntime.dll. Fixed for the life of the process. */
  runtimeLibraryPath: string;
  /** Absolute path to `encoder-model.int8.onnx`. */
  encoderPath: string;
  /** Absolute path to `decoder_joint-model.int8.onnx`. */
  decoderJointPath: string;
  /** Absolute path to the NeMo feature extractor (`nemo80.onnx` or `nemo128.onnx`). */
  preprocessorPath: string;
  /** Absolute path to the SentencePiece `vocab.txt`. */
  vocabPath: string;
  /** ONNX Runtime intra-op threads. Defaults to min(4, ceil(cores / 2)). */
  threads?: number;
  /** Aborting cancels a load that has not reached the models yet. */
  signal?: AbortSignal;
}

export interface TranscribeOptions {
  /** 16 kHz mono PCM16, at most 8 minutes */
  samples: Int16Array;
  /** Aborting stops transcription before the next chunk or decode step and rejects. */
  signal?: AbortSignal;
}

export interface ParakeetEngine {
  /**
   * Clips over 30 s are cut at the quietest point between 20 s and 30 s and the
   * chunk texts joined with a space. One transcription at a time per engine: a
   * concurrent call rejects with a message containing "busy".
   */
  transcribe(options: TranscribeOptions): Promise<{ text: string }>;
  /** Cancels a running transcription and frees the sessions off the Node thread; later calls reject. */
  close(): Promise<void>;
}
