export interface ExtractEntryOptions {
  archivePath: string;
  format: "tgz" | "zip";
  /** Exact path of one regular file inside the archive (a leading `./` is ignored for tgz). */
  entry: string;
  /** Absolute file path. Nothing from the archive chooses it. */
  destination: string;
  /** The entry is rejected when larger. */
  maxBytes: number;
  signal?: AbortSignal;
}
