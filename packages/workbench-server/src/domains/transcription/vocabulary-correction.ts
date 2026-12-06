/**
 * Rule-based post-correction of a transcript with the user's vocabulary, for
 * local models (ChatGPT models get the vocabulary in the request instead).
 *
 * Conservative by design; each rule is covered by a test:
 * - A run of 1–4 words separated only by spaces is compared with each term,
 *   ignoring case, spaces and punctuation, so `nerve kit` can become
 *   `NerveKit` and `nervekit` can match `Nerve Kit`.
 * - A single spoken word must match the term exactly after that normalization
 *   (`sub-agent` becomes `Subagent`); `reach` and `nerves` never become `React`
 *   and `Nerve`. Ordinary words are not near-miss corrected.
 * - Near misses are only for a window of 2+ words joined or split: they are
 *   allowed an edit distance that grows with the term's length (none up to 4
 *   letters, 1 up to 9, then 2) and must keep their first letter.
 * - Two different terms equally close to the same words: no change.
 * - A single word that differs from its term only in case is left alone
 *   (`nerve` stays with `Nerve` in the vocabulary).
 */

const MAX_WINDOW_WORDS = 4;
const WORD = /[\p{L}\p{N}]+(?:['’-][\p{L}\p{N}]+)*/gu;

interface Word {
  start: number;
  end: number;
  key: string;
}

interface Term {
  text: string;
  key: string;
}

export function normalizeForMatch(text: string): string {
  return text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
}

function allowedEdits(length: number): number {
  if (length < 5) return 0;
  return length < 10 ? 1 : 2;
}

export function editDistance(a: string, b: string, limit: number): number {
  if (Math.abs(a.length - b.length) > limit) return limit + 1;
  let previous = Array.from({ length: b.length + 1 }, (_, index) => index);
  for (let row = 1; row <= a.length; row += 1) {
    const current = [row];
    let best = row;
    for (let column = 1; column <= b.length; column += 1) {
      const cost = a[row - 1] === b[column - 1] ? 0 : 1;
      const value = Math.min(
        previous[column] + 1,
        current[column - 1] + 1,
        previous[column - 1] + cost,
      );
      current.push(value);
      best = Math.min(best, value);
    }
    if (best > limit) return limit + 1;
    previous = current;
  }
  return previous[b.length];
}

function words(text: string): Word[] {
  return [...text.matchAll(WORD)].map((match) => ({
    start: match.index,
    end: match.index + match[0].length,
    key: normalizeForMatch(match[0]),
  }));
}

interface Match {
  term: Term;
  count: number;
  distance: number;
}

function bestMatch(
  text: string,
  all: readonly Word[],
  index: number,
  terms: readonly Term[],
): Match | undefined {
  let best: Match | undefined;
  let tied = false;
  let joined = "";
  for (let count = 1; count <= MAX_WINDOW_WORDS; count += 1) {
    const word = all[index + count - 1];
    if (!word) break;
    if (count > 1) {
      const gap = text.slice(all[index + count - 2].end, word.start);
      if (!/^ +$/.test(gap)) break;
    }
    joined += word.key;
    const surface = text.slice(all[index].start, word.end);
    // Words that already spell one of the terms are left as they are.
    if (terms.some((term) => term.text === surface)) continue;
    for (const term of terms) {
      const limit = allowedEdits(term.key.length);
      const distance = editDistance(joined, term.key, limit);
      if (distance > limit) continue;
      if (distance > 0 && (count === 1 || joined[0] !== term.key[0])) continue;
      // One word that differs only in case is how people write it, not an error.
      if (
        count === 1 &&
        distance === 0 &&
        surface.toLowerCase() === term.text.toLowerCase()
      ) {
        continue;
      }
      if (!best || distance < best.distance) {
        best = { term, count, distance };
        tied = false;
      } else if (distance === best.distance) {
        if (term.text !== best.term.text) tied = true;
        else if (count > best.count) best = { term, count, distance };
      }
    }
  }
  return tied ? undefined : best;
}

export function correctVocabulary(
  text: string,
  vocabulary: readonly string[],
): string {
  const terms: Term[] = [];
  for (const raw of vocabulary) {
    const term = raw.trim();
    const key = normalizeForMatch(term);
    if (key.length >= 3 && !terms.some((known) => known.text === term)) {
      terms.push({ text: term, key });
    }
  }
  if (terms.length === 0) return text;
  const all = words(text);
  let result = "";
  let cursor = 0;
  let index = 0;
  while (index < all.length) {
    const match = bestMatch(text, all, index, terms);
    if (!match) {
      index += 1;
      continue;
    }
    const last = all[index + match.count - 1];
    result += text.slice(cursor, all[index].start) + match.term.text;
    cursor = last.end;
    index += match.count;
  }
  return result + text.slice(cursor);
}
