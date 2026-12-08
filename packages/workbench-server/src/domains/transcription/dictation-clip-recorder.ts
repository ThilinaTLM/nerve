import { randomBytes } from "node:crypto";
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";

/**
 * Stage 1 of the local language model proposal (temporary, opt-in with `NERVE_DICTATE_CLIPS=1`):
 * one dictation as it reached the server, kept to build the real-dictation
 * benchmark. Never uploaded.
 */
export interface DictationClip {
  createdAt: Date;
  /** The uploaded audio exactly as received. */
  audio: Uint8Array;
  extension: string;
  durationMs: number;
  provider: "local" | "chatgpt";
  model: string;
  packVersion: string | null;
  /** The engine's output before vocabulary correction; equals `text` for ChatGPT; null when transcription failed. */
  rawText: string | null;
  /** The text returned to the app; null when transcription failed. */
  text: string | null;
  vocabularyTerms: number;
  languages: readonly string[];
  /** Error code when transcription failed (for example `EMPTY_TRANSCRIPTION`). */
  error: string | null;
}

/** Writes each clip as `<id>.<ext>` plus `<id>.json` under the clips folder. Errors are reported, never thrown. */
export class DictationClipRecorder {
  readonly #folder: string;
  readonly #nerveVersion: string;
  readonly #warn: (message: string, context?: Record<string, unknown>) => void;

  constructor(deps: {
    folder: string;
    nerveVersion: string;
    warn(message: string, context?: Record<string, unknown>): void;
  }) {
    this.#folder = deps.folder;
    this.#nerveVersion = deps.nerveVersion;
    this.#warn = deps.warn;
  }

  /** Saves the clip in the background; returns the write so tests can await it. */
  record(clip: DictationClip): Promise<void> {
    return this.#write(clip).catch((error: unknown) =>
      this.#warn("Could not save dictation clip", {
        error: error instanceof Error ? error.message : String(error),
      }),
    );
  }

  async #write(clip: DictationClip): Promise<void> {
    const id = clipId(clip.createdAt);
    await mkdir(this.#folder, { recursive: true });
    await writeFile(join(this.#folder, `${id}.${clip.extension}`), clip.audio);
    const meta = {
      id,
      createdAt: clip.createdAt.toISOString(),
      nerveVersion: this.#nerveVersion,
      durationMs: clip.durationMs,
      provider: clip.provider,
      model: clip.model,
      packVersion: clip.packVersion,
      rawText: clip.rawText,
      text: clip.text,
      vocabularyTerms: clip.vocabularyTerms,
      languages: clip.languages,
      error: clip.error,
    };
    await writeFile(
      join(this.#folder, `${id}.json`),
      `${JSON.stringify(meta, null, 2)}\n`,
    );
  }
}

/** `20261208T101523Z-3f9c`: UTC time to the second plus a random suffix. */
function clipId(at: Date): string {
  const stamp = at
    .toISOString()
    .replace(/\.\d{3}Z$/, "Z")
    .replace(/[-:]/g, "");
  return `${stamp}-${randomBytes(2).toString("hex")}`;
}
