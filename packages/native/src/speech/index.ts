import { binding } from "../binding/loader.js";
import type {
  NativeKokoroEngine,
  NativeSpeechBinding,
  NativeSpeechCancel,
} from "./binding.js";
import type {
  KokoroEngine,
  KokoroEngineOptions,
  SynthesizeOptions,
  SynthesizedAudio,
} from "./contracts.js";

export type * from "./contracts.js";

const native = binding as typeof binding & NativeSpeechBinding;

/** False when the addon was built without the speech domain. */
export function isAvailable(): boolean {
  return (
    typeof native.loadKokoroEngine === "function" &&
    typeof native.NativeSpeechCancel === "function"
  );
}

/**
 * Runs `start` with a native cancel token wired to `signal`. A pending abort
 * rejects before native work starts.
 */
async function withSignal<T>(
  signal: AbortSignal | undefined,
  start: (cancel: NativeSpeechCancel) => Promise<T>,
): Promise<T> {
  const Cancel = native.NativeSpeechCancel;
  if (typeof Cancel !== "function")
    throw new Error("Native speech support is not available");
  signal?.throwIfAborted();
  const token = new Cancel();
  const onAbort = () => token.cancel();
  signal?.addEventListener("abort", onAbort, { once: true });
  try {
    const result = await start(token);
    return result;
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
 * path later rejects) and the Kokoro model. Runs off the Node thread.
 */
export async function loadKokoroEngine(
  options: KokoroEngineOptions,
): Promise<KokoroEngine> {
  const load = native.loadKokoroEngine;
  if (typeof load !== "function")
    throw new Error("Native speech support is not available");
  const { signal, ...rest } = options;
  const handle = await withSignal(signal, (cancel) =>
    load.call(native, rest, cancel),
  );
  return new Engine(handle);
}

class Engine implements KokoroEngine {
  #handle: NativeKokoroEngine | undefined;

  constructor(handle: NativeKokoroEngine) {
    this.#handle = handle;
  }

  async synthesize(options: SynthesizeOptions): Promise<SynthesizedAudio> {
    const handle = this.#handle;
    if (!handle) throw new Error("The speech engine is closed");
    return await withSignal(options.signal, (cancel) =>
      handle.synthesize(options.text, options.voice, options.speed, cancel),
    );
  }

  async close(): Promise<void> {
    const handle = this.#handle;
    this.#handle = undefined;
    if (handle) await handle.close();
  }
}
