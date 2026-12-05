import { binding } from "../binding/loader.js";
import type { NativeArchiveBinding } from "./binding.js";
import type { ExtractEntryOptions } from "./contracts.js";

export type * from "./contracts.js";

const native = binding as typeof binding & NativeArchiveBinding;

/** True when the loaded addon includes the archive domain. */
export function isAvailable(): boolean {
  return (
    typeof native.extractArchiveEntry === "function" &&
    typeof native.NativeArchiveCancel === "function"
  );
}

/**
 * Extracts one named regular file from a `.tgz` or `.zip` into `destination`
 * (temp file + rename). Links, directories and a missing entry reject, as does
 * an entry over `maxBytes`. Runs off the Node thread.
 */
export async function extractEntry(
  options: ExtractEntryOptions,
): Promise<{ bytes: number }> {
  const extract = native.extractArchiveEntry;
  const Cancel = native.NativeArchiveCancel;
  if (typeof extract !== "function" || typeof Cancel !== "function")
    throw new Error("Native archive support is not available");
  const { signal, ...request } = options;
  signal?.throwIfAborted();
  const token = new Cancel();
  const onAbort = () => token.cancel();
  signal?.addEventListener("abort", onAbort, { once: true });
  try {
    return await extract.call(native, request, token);
  } catch (error) {
    if (signal?.aborted) signal.throwIfAborted();
    throw error;
  } finally {
    signal?.removeEventListener("abort", onAbort);
  }
}
