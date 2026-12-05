import { sleep } from "@nervekit/primitives";

/**
 * Paces piece requests by the audio clock, not by display frames (those stop
 * in background tabs and minimized windows). A piece is requested once the
 * previous one is audible. While the clock is suspended (paused) `now` stands
 * still, so the wait simply continues; nothing is requested again.
 */
export class PieceGate {
  #starts = new Map<number, number>();

  /** `now` is the audible audio time (context time minus output latency). */
  constructor(
    private readonly now: () => number,
    private readonly pollMs = 250,
  ) {}

  /** Piece `piece` starts being audible at audio time `at`. */
  started(piece: number, at: number): void {
    if (!this.#starts.has(piece)) this.#starts.set(piece, at);
  }

  /** Resolves once `piece` is audible (at once if it made no audio); rejects when aborted. */
  async untilAudible(piece: number, signal: AbortSignal): Promise<void> {
    for (;;) {
      const at = this.#starts.get(piece);
      if (at === undefined) return;
      const remaining = at - this.now();
      if (remaining <= 0) return;
      await sleep(
        Math.min(Math.max(remaining * 1000, 10), this.pollMs),
        signal,
      );
    }
  }
}
