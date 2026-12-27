import { once } from "node:events";
import type { Readable, Writable } from "node:stream";
import { encodeFrame, FrameDecoder } from "./frames.js";

export type WireErrorCode =
  | "bad_request"
  | "unsupported"
  | "auth"
  | "oauth"
  | "provider"
  | "stream"
  | "model_source"
  | "cancelled"
  | "internal";

const WIRE_CODES = new Set<string>([
  "bad_request",
  "unsupported",
  "auth",
  "oauth",
  "provider",
  "stream",
  "model_source",
  "cancelled",
  "internal",
]);

export class RpcError extends Error {
  constructor(
    readonly code: WireErrorCode,
    message: string,
  ) {
    super(message);
  }
}

export type Frame =
  | { k: "req"; id: number; m: string; p: unknown }
  | { k: "res"; id: number; ok: unknown }
  | {
      k: "res";
      id: number;
      err: { code: WireErrorCode; message: string };
    }
  | { k: "ev"; id: number; e: unknown }
  | { k: "cancel"; id: number };

export type RequestContext = {
  id: number;
  signal: AbortSignal;
  emit(event: unknown): void;
};

export type Handler = (
  params: never,
  context: RequestContext,
) => unknown | Promise<unknown>;

/** Both directions of the protocol over one pair of byte streams. */
export class Peer {
  #decoder = new FrameDecoder();
  #nextId = 1;
  #running = new Map<number, AbortController>();
  #pending = new Map<
    number,
    {
      resolve(value: unknown): void;
      reject(error: Error): void;
      onEvent?: (event: unknown) => void;
    }
  >();
  #writes: Promise<void> = Promise.resolve();

  constructor(
    private readonly input: Readable,
    private readonly output: Writable,
    private readonly handlers: Record<string, Handler>,
    private readonly onClose: () => void,
    private readonly onFatal: (error: Error) => void,
  ) {}

  start(): void {
    this.input.on("data", (chunk: Buffer) => {
      let frames: unknown[];
      try {
        frames = this.#decoder.push(chunk);
      } catch (error) {
        this.onFatal(error as Error);
        return;
      }
      // Arrival order: a `cancel` takes effect before any later request starts.
      for (const frame of frames) this.#dispatch(frame as Frame);
    });
    this.input.on("end", () => this.onClose());
  }

  /**
   * Sends a request. An abort sends `cancel`; the promise still settles with
   * the response, which the caller must handle (a lease may have been granted).
   */
  request(
    method: string,
    params: unknown,
    signal?: AbortSignal,
    onEvent?: (event: unknown) => void,
  ) {
    const id = this.#nextId++;
    const response = new Promise<unknown>((resolve, reject) => {
      this.#pending.set(id, { resolve, reject, onEvent });
    });
    void this.#send({ k: "req", id, m: method, p: params });
    const cancel = () => void this.#send({ k: "cancel", id });
    if (signal?.aborted) cancel();
    else signal?.addEventListener("abort", cancel, { once: true });
    return response.finally(() => signal?.removeEventListener("abort", cancel));
  }

  /** Resolves when everything sent so far has left the process. */
  flushed(): Promise<void> {
    return this.#writes;
  }

  /** Fails the requests that can no longer be answered. */
  close(error: Error): void {
    for (const pending of this.#pending.values()) pending.reject(error);
    this.#pending.clear();
  }

  abortRequests(except?: number): void {
    for (const [id, controller] of this.#running)
      if (id !== except) controller.abort();
  }

  #send(frame: Frame): Promise<void> {
    let bytes: Buffer;
    try {
      bytes = encodeFrame(frame);
    } catch (error) {
      this.onFatal(error as Error);
      return this.#writes;
    }
    this.#writes = this.#writes.then(async () => {
      if (!this.output.write(bytes)) await once(this.output, "drain");
    });
    return this.#writes;
  }

  #dispatch(frame: Frame): void {
    if (frame.k === "req") void this.#serve(frame);
    else if (frame.k === "cancel") this.#running.get(frame.id)?.abort();
    else if (frame.k === "ev") this.#pending.get(frame.id)?.onEvent?.(frame.e);
    else if (frame.k === "res") {
      const pending = this.#pending.get(frame.id);
      this.#pending.delete(frame.id);
      if ("err" in frame)
        pending?.reject(new RpcError(frame.err.code, frame.err.message));
      else pending?.resolve(frame.ok);
    }
  }

  async #serve(frame: Extract<Frame, { k: "req" }>): Promise<void> {
    const { id, m: method } = frame;
    const controller = new AbortController();
    this.#running.set(id, controller);
    try {
      const handler = Object.hasOwn(this.handlers, method)
        ? this.handlers[method]
        : undefined;
      if (!handler)
        throw new RpcError("unsupported", `Unknown method: ${method}`);
      const result = await handler(frame.p as never, {
        id,
        signal: controller.signal,
        emit: (event) => void this.#send({ k: "ev", id, e: event }),
      });
      await this.#send({
        k: "res",
        id,
        ok: result === undefined ? {} : result,
      });
    } catch (error) {
      await this.#send({
        k: "res",
        id,
        err: wireError(error, controller.signal.aborted),
      });
    } finally {
      this.#running.delete(id);
    }
  }
}

function wireError(
  error: unknown,
  aborted: boolean,
): { code: WireErrorCode; message: string } {
  const message = error instanceof Error ? error.message : String(error);
  if (error instanceof RpcError) return { code: error.code, message };
  if (aborted) return { code: "cancelled", message };
  // pi's `ModelsError` codes are wire codes; its message passes through.
  const code = (error as { code?: unknown } | undefined)?.code;
  return {
    code:
      typeof code === "string" && WIRE_CODES.has(code)
        ? (code as WireErrorCode)
        : "internal",
    message,
  };
}
