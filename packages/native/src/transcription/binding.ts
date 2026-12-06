export interface NativeTranscriptionCancel {
  cancel(): void;
}

export interface NativeParakeetLoadOptions {
  runtimeLibraryPath: string;
  encoderPath: string;
  decoderJointPath: string;
  preprocessorPath: string;
  vocabPath: string;
  threads?: number;
}

export interface NativeParakeetEngine {
  transcribe(
    samples: Int16Array,
    cancel: NativeTranscriptionCancel,
  ): Promise<{ text: string }>;
  close(): Promise<void>;
}

/** Optional: addons built before the transcription domain lack these members. */
export interface NativeTranscriptionBinding {
  NativeTranscriptionCancel?: new () => NativeTranscriptionCancel;
  loadParakeetEngine?(
    options: NativeParakeetLoadOptions,
    cancel: NativeTranscriptionCancel,
  ): Promise<NativeParakeetEngine>;
}
