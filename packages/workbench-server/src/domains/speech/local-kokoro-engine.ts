import { SerialQueue } from "@nervekit/primitives";
import { splitSentenceSpans } from "./sentence-splitter.js";
import type {
  ResolvedLocalEngine,
  SpeechChunk,
  SpeechEngine,
  SpeechSynthesisOptions,
} from "./speech-engine.js";

/** The native engine handle (`KokoroEngine` of `@nervekit/native`). */
export interface KokoroEngine {
  synthesize(options: {
    text: string;
    voice: string;
    speed: number;
    signal?: AbortSignal;
  }): Promise<{ sampleRate: number; samples: Int16Array }>;
  close(): Promise<void>;
}

/** The part of the `@nervekit/native` speech façade this adapter uses (`native.speech`). */
export interface NativeSpeech {
  loadKokoroEngine(options: {
    runtimeLibraryPath: string;
    modelPath: string;
    voicesDir: string;
    threads?: number;
    signal?: AbortSignal;
  }): Promise<KokoroEngine>;
}

/** Thin adapter over the native Kokoro engine: splits text into sentences and yields each as PCM. */
export class LocalKokoroEngine implements SpeechEngine {
  readonly #resolved: ResolvedLocalEngine;
  readonly #native: NativeSpeech;
  #engine: Promise<KokoroEngine> | undefined;
  /**
   * The native engine runs one synthesis at a time and rejects overlap as
   * busy. A stopped reading's sentence keeps running natively after its
   * listener left, so every native call waits for the previous to settle.
   */
  readonly #calls = new SerialQueue();

  constructor(resolved: ResolvedLocalEngine, native: NativeSpeech) {
    this.#resolved = resolved;
    this.#native = native;
  }

  async load(signal?: AbortSignal): Promise<void> {
    await this.#ensure(signal);
  }

  #ensure(signal?: AbortSignal): Promise<KokoroEngine> {
    this.#engine ??= this.#native
      .loadKokoroEngine({
        runtimeLibraryPath: this.#resolved.runtimeLibraryPath,
        modelPath: this.#resolved.modelPath,
        voicesDir: this.#resolved.voicesDir,
        signal,
      })
      .catch((error) => {
        this.#engine = undefined;
        throw error;
      });
    return this.#engine;
  }

  async *synthesize(
    text: string,
    options: SpeechSynthesisOptions,
  ): AsyncIterable<SpeechChunk> {
    const engine = await this.#ensure(options.signal);
    for (const sentence of splitSentenceSpans(text)) {
      options.signal?.throwIfAborted();
      const { sampleRate, samples } = await this.#calls.run(() => {
        options.signal?.throwIfAborted();
        return engine.synthesize({
          text: sentence.text,
          voice: options.voice,
          speed: options.speed,
          signal: options.signal,
        });
      });
      yield { sampleRate, samples, start: sentence.start, end: sentence.end };
    }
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
