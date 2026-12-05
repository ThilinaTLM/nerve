import { binding } from "../binding/loader.js";
import type {
  NativeParakeetEngine,
  NativeTranscriptionBinding,
  NativeTranscriptionCancel,
} from "./binding.js";
import type {
  ParakeetEngine,
  ParakeetEngineOptions,
  TranscribeOptions,
} from "./contracts.js";

export type * from "./contracts.js";

const native = binding as typeof binding & NativeTranscriptionBinding;

/** False when the addon was built without the transcription domain. */
export function isAvailable(): boolean {
  return (
    typeof native.loadParakeetEngine === "function" &&
    typeof native.NativeTranscriptionCancel === "function"
  );
}

/**
 * Runs `start` with a native cancel token wired to `signal`. A pending abort
 * rejects before native work starts.
 */
async function withSignal<T>(
  signal: AbortSignal | undefined,
  start: (cancel: NativeTranscriptionCancel) => Promise<T>,
): Promise<T> {
  const Cancel = native.NativeTranscriptionCancel;
  if (typeof Cancel !== "function")
    throw new Error("Native transcription support is not available");
  signal?.throwIfAborted();
  const token = new Cancel();
  const onAbort = () => token.cancel();
  signal?.addEventListener("abort", onAbort, { once: true });
  try {
    return await start(token);
  } catch (error) {
    // A cancelled native call rejects with its own message; report the abort reason.
    if (signal?.aborted) signal.throwIfAborted();
    throw error;
  } finally {
    signal?.removeEventListener("abort", onAbort);
  }
}

/**
 * Loads ONNX Runtime from `runtimeLibraryPath` (once per process; a different
 * path later rejects) and the Parakeet models. Runs off the Node thread.
 */
export async function loadParakeetEngine(
  options: ParakeetEngineOptions,
): Promise<ParakeetEngine> {
  const load = native.loadParakeetEngine;
  if (typeof load !== "function")
    throw new Error("Native transcription support is not available");
  const { signal, ...rest } = options;
  const handle = await withSignal(signal, (cancel) =>
    load.call(native, rest, cancel),
  );
  return new Engine(handle);
}

class Engine implements ParakeetEngine {
  #handle: NativeParakeetEngine | undefined;

  constructor(handle: NativeParakeetEngine) {
    this.#handle = handle;
  }

  async transcribe(options: TranscribeOptions): Promise<{ text: string }> {
    const handle = this.#handle;
    if (!handle) throw new Error("The transcription engine is closed");
    return await withSignal(options.signal, (cancel) =>
      handle.transcribe(options.samples, cancel),
    );
  }

  async close(): Promise<void> {
    const handle = this.#handle;
    this.#handle = undefined;
    if (handle) await handle.close();
  }
}
