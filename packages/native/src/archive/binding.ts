export interface NativeArchiveCancel {
  cancel(): void;
}

/** Optional: addons built before the archive domain lack these members. */
export interface NativeArchiveBinding {
  NativeArchiveCancel?: new () => NativeArchiveCancel;
  extractArchiveEntry?(
    options: {
      archivePath: string;
      format: string;
      entry: string;
      destination: string;
      maxBytes: number;
    },
    cancel: NativeArchiveCancel,
  ): Promise<{ bytes: number }>;
}
