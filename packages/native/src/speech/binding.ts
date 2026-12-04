export interface NativeSpeechCancel {
  cancel(): void;
}

export interface NativeKokoroLoadOptions {
  runtimeLibraryPath: string;
  modelPath: string;
  voicesDir: string;
  threads?: number;
}

export interface NativeKokoroEngine {
  synthesize(
    text: string,
    voice: string,
    speed: number,
    cancel: NativeSpeechCancel,
  ): Promise<{ sampleRate: number; samples: Int16Array }>;
  close(): Promise<void>;
}

/** Optional: addons built before the speech domain lack these members. */
export interface NativeSpeechBinding {
  NativeSpeechCancel?: new () => NativeSpeechCancel;
  loadKokoroEngine?(
    options: NativeKokoroLoadOptions,
    cancel: NativeSpeechCancel,
  ): Promise<NativeKokoroEngine>;
}
