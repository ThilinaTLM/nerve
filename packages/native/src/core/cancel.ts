/** A native cancel token constructor, as exported by each domain's binding. */
export interface CancelToken {
  cancel(): void;
}

/**
 * Runs `start` with a native cancel token wired to `signal`. A pending abort
 * rejects before native work starts; an abort during the call reports the
 * abort reason instead of the native cancellation message.
 */
export async function withCancelToken<T, C extends CancelToken>(
  Cancel: (new () => C) | undefined,
  unavailable: string,
  signal: AbortSignal | undefined,
  start: (cancel: C) => Promise<T>,
): Promise<T> {
  if (typeof Cancel !== "function") throw new Error(unavailable);
  signal?.throwIfAborted();
  const token = new Cancel();
  const onAbort = () => token.cancel();
  signal?.addEventListener("abort", onAbort, { once: true });
  try {
    return await start(token);
  } catch (error) {
    if (signal?.aborted) signal.throwIfAborted();
    throw error;
  } finally {
    signal?.removeEventListener("abort", onAbort);
  }
}
