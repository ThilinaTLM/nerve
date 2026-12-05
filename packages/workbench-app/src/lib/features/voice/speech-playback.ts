import {
  SpeechFrameDecoder,
  type SpeechStreamHeader,
} from "@nervekit/contracts/speech";

/** Error raised by the speech stream after it started (an `error` frame). */
export class SpeechStreamFailure extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "SpeechStreamFailure";
  }
}

/** Int16 PCM → Float32 in [-1, 1] for a Web Audio buffer. */
export function pcmToFloat32(samples: Int16Array): Float32Array<ArrayBuffer> {
  const out = new Float32Array(samples.length);
  for (let i = 0; i < samples.length; i += 1) out[i] = samples[i]! / 32768;
  return out;
}

/**
 * Places chunks back to back on the audio clock. The first chunk (and one that
 * arrives after the previous ended) starts a short lead after now, so a late
 * chunk never starts in the past and a gap stays a gap rather than a skip.
 */
export class PlaybackClock {
  #cursor = 0;

  constructor(readonly leadSeconds = 0.05) {}

  /** Start time for a chunk of `duration` seconds at audio time `now`. */
  schedule(now: number, duration: number): number {
    const start = Math.max(this.#cursor, now + this.leadSeconds);
    this.#cursor = start + duration;
    return start;
  }

  /** Audio time at which the last scheduled chunk ends. */
  get end(): number {
    return this.#cursor;
  }
}

export type SpeechStreamHandlers = {
  onHeader: (header: SpeechStreamHeader) => void;
  /** The `[start, end)` range of the request text the next PCM frame speaks. */
  onMark?: (start: number, end: number) => void;
  onPcm: (samples: Int16Array) => void;
};

/**
 * Reads a `application/vnd.nerve.speech-stream` body, calling the handlers per
 * frame as it arrives. Resolves after the `end` frame; rejects on an `error`
 * frame, a PCM frame before the header, or a body that ends early.
 */
export async function readSpeechStream(
  body: ReadableStream<Uint8Array>,
  handlers: SpeechStreamHandlers,
): Promise<void> {
  const decoder = new SpeechFrameDecoder();
  const reader = body.getReader();
  let headerSeen = false;
  let finished = false;
  // A mark covers the next PCM frame only; an empty frame uses it up.
  let pendingMark: { start: number; end: number } | undefined;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      for (const frame of decoder.push(value)) {
        switch (frame.type) {
          case "header":
            headerSeen = true;
            handlers.onHeader(frame.header);
            break;
          case "mark":
            pendingMark = { start: frame.start, end: frame.end };
            break;
          case "pcm":
            if (!headerSeen)
              throw new Error("Speech stream sent audio before its header.");
            if (frame.samples.length > 0) {
              if (pendingMark)
                handlers.onMark?.(pendingMark.start, pendingMark.end);
              handlers.onPcm(frame.samples);
            }
            pendingMark = undefined;
            break;
          case "error":
            throw new SpeechStreamFailure(
              frame.error.code,
              frame.error.message,
            );
          case "end":
            finished = true;
            return;
        }
      }
    }
    throw new Error("The speech stream ended early.");
  } finally {
    // Cancel an unfinished stream so the server drops it (and its lock) now.
    if (!finished) await reader.cancel().catch(() => undefined);
    reader.releaseLock();
  }
}

export type TimelineEntry<T> = { start: number; end: number; value: T };

/**
 * What is audible at an audio time: chunks scheduled on the audio clock, each
 * with the value (the text range it speaks) to report while it plays.
 */
export class PlaybackTimeline<T> {
  #entries: TimelineEntry<T>[] = [];

  add(start: number, duration: number, value: T): void {
    this.#entries.push({ start, end: start + duration, value });
  }

  /**
   * The value of the chunk playing at `time`. Between chunks (a gap while the
   * next one streams in) the last one that played stays current; before the
   * first chunk starts there is none.
   */
  at(time: number): T | undefined {
    let current: T | undefined;
    for (const entry of this.#entries) {
      if (entry.start > time) break;
      current = entry.value;
    }
    return current;
  }

  clear(): void {
    this.#entries = [];
  }
}

/** The segments a text range covers, in order. */
export function segmentsInRange<S extends { start: number; end: number }>(
  segments: readonly S[],
  range: { start: number; end: number },
): S[] {
  return segments.filter(
    (segment) => segment.start < range.end && segment.end > range.start,
  );
}
