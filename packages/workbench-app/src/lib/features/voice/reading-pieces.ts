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

const isHighSurrogate = (code: number) => code >= 0xd800 && code <= 0xdbff;

/** Where to cut `text[start, end)` so the head is at most `max` chars. */
function cutPoint(
  text: string,
  start: number,
  end: number,
  max: number,
): number {
  const limit = start + max;
  if (end <= limit) return end;
  const window = text.slice(start, limit);
  let cut = -1;
  for (const match of window.matchAll(
    /[.!?\u3002\uff01\uff1f\u2026]["'\u201d)\]]*\s+/g,
  )) {
    cut = start + match.index + match[0].length;
  }
  if (cut <= start) {
    const space = window.search(/\s\S*$/);
    cut = space > 0 ? start + space + 1 : -1;
  }
  if (cut <= start) {
    cut = limit;
    if (isHighSurrogate(text.charCodeAt(cut - 1)) && cut - 1 > start) cut -= 1;
  }
  return cut;
}

/** Cuts units longer than `max` chars into several, each with its share of the segment. */
function capUnits(text: string, group: Unit[], max: number): Unit[] {
  return group.flatMap((unit) => {
    if (unit.end - unit.start <= max) return [unit];
    const parts: Unit[] = [];
    for (let at = unit.start; at < unit.end;) {
      const cut = cutPoint(text, at, unit.end, max);
      parts.push({
        start: at,
        end: cut,
        segments: unit.segments.map((segment) => ({
          ...segment,
          start: at,
          end: cut,
        })),
      });
      at = cut;
    }
    return parts;
  });
}

/**
 * Splits a reading, from `startBlock` on, into pieces at block boundaries:
 * the first about `firstChars` long, the rest about `maxChars`. A block
 * longer than a piece is cut between its sentences, never mid-sentence, and
 * a single block or line over the server's request limit is cut at a
 * sentence, else a word, else a character (never inside a surrogate pair).
 */
export function splitReading(
  reading: SpeakableReading,
  options: { startBlock?: number; limits?: PieceLimits } = {},
): ReadingPiece[] {
  const { startBlock = 0, limits = DEFAULT_PIECE_LIMITS } = options;
  const pieces: ReadingPiece[] = [];
  let current: Unit[] = [];

  const limit = () =>
    Math.min(
      pieces.length === 0 ? limits.firstChars : limits.maxChars,
      SPEECH_TEXT_MAX_CHARS,
    );
  const size = (units: readonly Unit[]) =>
    units.length ? units.at(-1)!.end - units[0]!.start : 0;
  const flush = () => {
    if (!current.length) return;
    const start = current[0]!.start;
    const end = current.at(-1)!.end;
    pieces.push({
      text: reading.text.slice(start, end),
      segments: current
        .flatMap((unit) => unit.segments)
        .map((segment) => ({
          ...segment,
          start: segment.start - start,
          end: segment.end - start,
        })),
    });
    current = [];
  };

  for (const rawGroup of unitsOf(reading, startBlock)) {
    const group = capUnits(reading.text, rawGroup, SPEECH_TEXT_MAX_CHARS);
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
