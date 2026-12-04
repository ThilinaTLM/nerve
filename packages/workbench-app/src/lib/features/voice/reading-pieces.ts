import { SPEECH_TEXT_MAX_CHARS } from "@nervekit/contracts/speech";
import type { SpeakableReading, SpeakableSegment } from "./speakable-text";

/**
 * One synthesize request of a long reading. `segments` are rebased to
 * `text`, so the `[start, end)` marks the server sends for the piece map
 * straight onto them.
 */
export type ReadingPiece = {
  text: string;
  segments: SpeakableSegment[];
};

export type PieceLimits = {
  /** The first piece is small so audio starts quickly. */
  firstChars: number;
  /** Target size of the pieces after it. */
  maxChars: number;
};

export const DEFAULT_PIECE_LIMITS: PieceLimits = {
  firstChars: 400,
  maxChars: 2200,
};

/** A stretch of the reading text that may not be cut: a top-level block, or a line. */
type Unit = { start: number; end: number; segments: SpeakableSegment[] };

/**
 * Units to cut pieces from. With segments, one per top-level block (a block
 * taller than a piece is cut between its segments). Without (plain text),
 * one per line.
 */
function unitsOf(reading: SpeakableReading, startBlock: number): Unit[][] {
  const { text, segments } = reading;
  if (!segments.length) {
    const groups: Unit[][] = [];
    let at = 0;
    for (const line of text.split("\n")) {
      if (line.trim()) {
        groups.push([{ start: at, end: at + line.length, segments: [] }]);
      }
      at += line.length + 1;
    }
    return groups;
  }
  const groups: Unit[][] = [];
  let block: number | undefined;
  for (const segment of segments) {
    if (segment.block < startBlock) continue;
    if (segment.block !== block) {
      block = segment.block;
      groups.push([]);
    }
    groups
      .at(-1)!
      .push({ start: segment.start, end: segment.end, segments: [segment] });
  }
  return groups;
}

/**
 * Splits a reading, from `startBlock` on, into pieces at block boundaries:
 * the first about `firstChars` long, the rest about `maxChars`. A block
 * longer than a piece is cut between its sentences, never mid-sentence, and
 * no piece exceeds the server's request limit.
 */
export function splitReading(
  reading: SpeakableReading,
  options: { startBlock?: number; limits?: PieceLimits } = {},
): ReadingPiece[] {
  const { startBlock = 0, limits = DEFAULT_PIECE_LIMITS } = options;
  const pieces: ReadingPiece[] = [];
  let current: Unit[] = [];

  const limit = () =>
    pieces.length === 0 ? limits.firstChars : limits.maxChars;
  const size = (units: readonly Unit[]) =>
    units.length ? units.at(-1)!.end - units[0]!.start : 0;
  const flush = () => {
    if (!current.length) return;
    const start = current[0]!.start;
    const end = Math.min(current.at(-1)!.end, start + SPEECH_TEXT_MAX_CHARS);
    pieces.push({
      text: reading.text.slice(start, end),
      segments: current
        .flatMap((unit) => unit.segments)
        .filter((segment) => segment.start < end)
        .map((segment) => ({
          ...segment,
          start: segment.start - start,
          end: Math.min(segment.end, end) - start,
        })),
    });
    current = [];
  };

  for (const group of unitsOf(reading, startBlock)) {
    if (current.length && size([...current, ...group]) > limit()) flush();
    if (size(group) <= limit()) {
      current.push(...group);
      continue;
    }
    for (const unit of group) {
      if (current.length && size([...current, unit]) > limit()) flush();
      current.push(unit);
    }
  }
  flush();
  return pieces;
}

/** The top-level blocks that are spoken (some, like rules, have no text), ascending. */
export function spokenBlocks(segments: readonly SpeakableSegment[]): number[] {
  const blocks: number[] = [];
  for (const { block } of segments) {
    if (blocks.at(-1) !== block) blocks.push(block);
  }
  return blocks;
}

/** After this long into a block, "previous" restarts it instead of leaving it. */
export const RESTART_BLOCK_AFTER_SECONDS = 2;

/**
 * The block a skip goes to, or undefined when there is nowhere to go (next
 * on the last paragraph). Skips move between paragraphs: a heading and the
 * block after it are one unit, and a unit starts at its heading so the
 * section title is heard. Previous restarts the current block when the
 * reader is past `RESTART_BLOCK_AFTER_SECONDS` into it, else goes to the
 * unit before the current one.
 */
export function skipTarget(
  blocks: readonly number[],
  headings: readonly { block: number }[],
  current: number,
  direction: 1 | -1,
  elapsedSeconds: number,
): number | undefined {
  const headingBlocks = new Set(headings.map((heading) => heading.block));
  const units: { start: number; body: number }[] = [];
  let heading: number | undefined;
  for (const block of blocks) {
    if (headingBlocks.has(block)) {
      heading ??= block;
    } else {
      units.push({ start: heading ?? block, body: block });
      heading = undefined;
    }
  }
  if (!units.length) return undefined;
  const index = units.findLastIndex((unit) => unit.start <= current);
  if (direction === 1) return units[index + 1]?.start;
  if (index < 0) return units[0]!.start;
  if (elapsedSeconds > RESTART_BLOCK_AFTER_SECONDS) return current;
  // A trailing heading with no paragraph after it belongs to the last unit.
  if (current > units[index]!.body) return units[index]!.start;
  return (units[index - 1] ?? units[index]!).start;
}
