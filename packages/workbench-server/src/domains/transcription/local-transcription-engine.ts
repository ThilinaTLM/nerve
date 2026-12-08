import { SerialQueue } from "@nervekit/primitives";
import { ApplicationError } from "../../core/application-error.js";
import type { LoadableEngine } from "../voice/on-demand-engine.js";
import type {
  TranscriptionAudio,
  TranscriptionContext,
  TranscriptionEngine,
  TranscriptionResult,
} from "./transcription-engine.js";
import { correctVocabulary } from "./vocabulary-correction.js";
import { parseWavPcm16Mono16k } from "./wav.js";

/** Where an installed local model's files are, resolved from its pack. */
export interface ResolvedLocalTranscription {
  packId: string;
  runtimeLibraryPath: string;
  encoderPath: string;
  decoderJointPath: string;
  preprocessorPath: string;
  vocabPath: string;
}

/** The native engine handle (`ParakeetEngine` of `@nervekit/native`). */
export interface ParakeetEngine {
  transcribe(options: {
    samples: Int16Array;
    signal?: AbortSignal;
  }): Promise<{ text: string }>;
  close(): Promise<void>;
}

/** The part of the `@nervekit/native` transcription façade this adapter uses. */
export interface NativeTranscription {
  loadParakeetEngine(options: {
    runtimeLibraryPath: string;
    encoderPath: string;
    decoderJointPath: string;
    preprocessorPath: string;
    vocabPath: string;
    threads?: number;
    signal?: AbortSignal;
  }): Promise<ParakeetEngine>;
}

/** Adapter over the native Parakeet engine: WAV in, corrected text out. */
export class LocalTranscriptionEngine
  implements TranscriptionEngine, LoadableEngine
{
  readonly #resolved: ResolvedLocalTranscription;
  readonly #native: NativeTranscription;
  #engine: Promise<ParakeetEngine> | undefined;
  /**
   * The native engine runs one clip at a time and rejects overlap as busy. A
   * cancelled clip keeps running natively after its request left, so every
   * native call waits for the previous to settle.
   */
  readonly #calls = new SerialQueue();

  constructor(
    resolved: ResolvedLocalTranscription,
    native: NativeTranscription,
  ) {
    this.#resolved = resolved;
    this.#native = native;
  }

  async load(signal?: AbortSignal): Promise<void> {
    await this.#ensure(signal);
  }

  #ensure(signal?: AbortSignal): Promise<ParakeetEngine> {
    this.#engine ??= this.#native
      .loadParakeetEngine({
        runtimeLibraryPath: this.#resolved.runtimeLibraryPath,
        encoderPath: this.#resolved.encoderPath,
        decoderJointPath: this.#resolved.decoderJointPath,
        preprocessorPath: this.#resolved.preprocessorPath,
        vocabPath: this.#resolved.vocabPath,
        signal,
      })
      .catch((error) => {
        this.#engine = undefined;
        throw error;
      });
    return this.#engine;
  }

  async transcribe(
    audio: TranscriptionAudio,
    context: TranscriptionContext,
  ): Promise<TranscriptionResult> {
    if (audio.format.extension !== "wav") {
      throw new ApplicationError(
        400,
        "UNSUPPORTED_AUDIO_TYPE",
        "Local dictation needs a WAV recording.",
      );
    }
    const samples = parseWavPcm16Mono16k(audio.data);
    const engine = await this.#ensure(context.signal);
    const { text } = await this.#calls.run(() => {
      context.signal?.throwIfAborted();
      return engine.transcribe({ samples, signal: context.signal });
    });
    const corrected = correctVocabulary(text.trim(), context.vocabulary);
    if (!corrected) {
      throw new ApplicationError(
        502,
        "EMPTY_TRANSCRIPTION",
        "No speech was recognized in the recording.",
      );
    }
    return { text: corrected, rawText: text };
  }

  async unload(): Promise<void> {
    const pending = this.#engine;
    this.#engine = undefined;
    if (!pending) return;
    await this.#calls.idle();
    const engine = await pending.catch(() => undefined);
    await engine?.close();
  }
}
