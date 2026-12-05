/** Splits plain speakable text into chunks that are synthesized and streamed one by one. */

export interface SentenceSplitOptions {
  /** A chunk never exceeds this many characters (unless a single word does). */
  maxChars?: number;
  /** Fragments shorter than this are merged into a neighbour when they fit. */
  minChars?: number;
}

const DEFAULT_MAX_CHARS = 280;
const DEFAULT_MIN_CHARS = 30;
/**
 * The first chunk decides when audio starts, so it stays short: it only
 * takes in the next sentence of its line when it is a fragment such as "8.".
 */
const FIRST_CHUNK_MIN_CHARS = 12;

const ABBREVIATIONS = new Set([
  "mr",
  "mrs",
  "ms",
  "dr",
  "prof",
  "sr",
  "jr",
  "st",
  "vs",
  "etc",
  "e.g",
  "i.e",
  "no",
  "fig",
]);

/** Ends a sentence: terminal punctuation, optional closing quote/bracket, then whitespace. */
const BOUNDARY = /[.!?…]+["'”’)\]]*\s+/g;

/** A chunk and the `[start, end)` range of the original text it was cut from. */
export interface SentenceSpan {
  text: string;
  start: number;
  end: number;
}

export function splitSentences(
  text: string,
  options: SentenceSplitOptions = {},
): string[] {
  return splitChunks(text, options);
}

/** Like {@link splitSentences}, with each chunk's offsets in `text`. */
export function splitSentenceSpans(
  text: string,
  options: SentenceSplitOptions = {},
): SentenceSpan[] {
  const chunks = splitChunks(text, options);
  const spans: SentenceSpan[] = [];
  let cursor = 0;
  for (const chunk of chunks) {
    while (cursor < text.length && /\s/.test(text[cursor])) cursor += 1;
    const start = cursor;
    for (const char of chunk) {
      if (/\s/.test(char)) {
        // One space in a chunk stands for a whole run of whitespace.
        while (cursor < text.length && /\s/.test(text[cursor])) cursor += 1;
      } else {
        cursor += char.length;
      }
    }
    spans.push({ text: chunk, start, end: cursor });
  }
  return spans;
}

function splitChunks(text: string, options: SentenceSplitOptions): string[] {
  const maxChars = options.maxChars ?? DEFAULT_MAX_CHARS;
  const minChars = Math.min(options.minChars ?? DEFAULT_MIN_CHARS, maxChars);
  // Short fragments merge only within their line: a line is a heading, list
  // item or block summary, and a chunk spanning two would be highlighted (and
  // timed) as one.
  const chunks: string[] = [];
  for (const paragraph of text.split(/\n+/)) {
    const normalized = paragraph.replace(/\s+/g, " ").trim();
    if (!normalized) continue;
    const pieces = splitParagraph(normalized).flatMap((sentence) =>
      capLength(sentence, maxChars),
    );
    chunks.push(...mergeShort(pieces, minChars, maxChars, chunks.length === 0));
  }
  return chunks;
}

function splitParagraph(paragraph: string): string[] {
  const sentences: string[] = [];
  let start = 0;
  BOUNDARY.lastIndex = 0;
  for (
    let match = BOUNDARY.exec(paragraph);
    match;
    match = BOUNDARY.exec(paragraph)
  ) {
    const end = match.index + match[0].length;
    const candidate = paragraph.slice(
      start,
      match.index + match[0].trimEnd().length,
    );
    if (endsWithAbbreviation(candidate, match[0])) continue;
    sentences.push(candidate.trim());
    start = end;
  }
  const rest = paragraph.slice(start).trim();
  if (rest) sentences.push(rest);
  return sentences;
}

function endsWithAbbreviation(candidate: string, boundary: string): boolean {
  if (!boundary.startsWith(".") || boundary.replace(/\s+$/, "") !== ".")
    return false;
  const word = /([\p{L}.]+)\.$/u.exec(candidate)?.[1]?.toLowerCase();
  if (!word) return false;
  if (ABBREVIATIONS.has(word)) return true;
  // Single capital initial such as "J. Smith".
  return /^\p{L}$/u.test(word);
}

function capLength(sentence: string, maxChars: number): string[] {
  if (sentence.length <= maxChars) return [sentence];
  for (const separator of [/[;:—–]\s+/g, /,\s+/g]) {
    const parts = splitAt(sentence, separator);
    if (parts.length > 1) return packParts(parts, maxChars);
  }
  const words = sentence.split(" ");
  if (words.length === 1) return hardCut(sentence, maxChars);
  return packParts(words, maxChars, " ");
}

/** Cuts an unbreakable run (URL, hash, base64) at the cap, keeping surrogate pairs whole. */
function hardCut(text: string, maxChars: number): string[] {
  const size = Math.max(1, maxChars);
  const out: string[] = [];
  let start = 0;
  while (start < text.length) {
    let end = Math.min(start + size, text.length);
    if (end < text.length) {
      const code = text.charCodeAt(end - 1);
      if (code >= 0xd800 && code <= 0xdbff && end - 1 > start) end -= 1;
    }
    out.push(text.slice(start, end));
    start = end;
  }
  return out;
}

function splitAt(text: string, separator: RegExp): string[] {
  const parts: string[] = [];
  let start = 0;
  separator.lastIndex = 0;
  for (let m = separator.exec(text); m; m = separator.exec(text)) {
    parts.push(text.slice(start, m.index + m[0].trimEnd().length));
    start = m.index + m[0].length;
  }
  parts.push(text.slice(start));
  return parts.filter((part) => part.length > 0);
}

/** Greedily joins parts up to `maxChars`; parts that are still too long are split further. */
function packParts(parts: string[], maxChars: number, joiner = " "): string[] {
  const out: string[] = [];
  let current = "";
  const flush = () => {
    if (current) out.push(current);
    current = "";
  };
  for (const part of parts) {
    if (part.length > maxChars) {
      flush();
      out.push(...capLength(part, maxChars));
      continue;
    }
    if (current && current.length + joiner.length + part.length > maxChars)
      flush();
    current = current ? `${current}${joiner}${part}` : part;
  }
  flush();
  return out;
}

function mergeShort(
  pieces: string[],
  minChars: number,
  maxChars: number,
  first: boolean,
): string[] {
  const out: string[] = [];
  for (const piece of pieces) {
    const last = out[out.length - 1];
    const tooShort =
      first && out.length === 1
        ? last !== undefined &&
          last.length < Math.min(minChars, FIRST_CHUNK_MIN_CHARS)
        : last !== undefined &&
          (last.length < minChars || piece.length < minChars);
    if (
      last !== undefined &&
      tooShort &&
      last.length + 1 + piece.length <= maxChars
    ) {
      out[out.length - 1] = `${last} ${piece}`;
    } else {
      out.push(piece);
    }
  }
  return out;
}
