import type { SpeakableSegment } from "./speakable-text";

/** Name of the CSS Custom Highlight the reading sentence is painted with. */
export const READ_ALOUD_HIGHLIGHT_NAME = "read-aloud";
/** Set on a block (code, table, diagram) while its summary is spoken. */
export const READ_ALOUD_BLOCK_ATTRIBUTE = "data-reading-aloud-block";

export type TextLocation = {
  startIndex: number;
  startOffset: number;
  endIndex: number;
  /** Exclusive end offset in the text at `endIndex`. */
  endOffset: number;
};

/**
 * Finds `sentence` in the concatenation of `texts` (the text nodes of a
 * block) ignoring whitespace, which Markdown and the browser both fold
 * differently. Returns where it starts and ends as text index + offset.
 */
export function locateText(
  texts: readonly string[],
  sentence: string,
): TextLocation | undefined {
  const wanted = sentence.replace(/\s+/g, "");
  if (!wanted) return undefined;
  let haystack = "";
  const origin: { index: number; offset: number }[] = [];
  texts.forEach((text, index) => {
    for (let offset = 0; offset < text.length; offset += 1) {
      if (/\s/.test(text[offset]!)) continue;
      haystack += text[offset];
      origin.push({ index, offset });
    }
  });
  const found = haystack.indexOf(wanted);
  if (found < 0) return undefined;
  const first = origin[found]!;
  const last = origin[found + wanted.length - 1]!;
  return {
    startIndex: first.index,
    startOffset: first.offset,
    endIndex: last.index,
    endOffset: last.offset + 1,
  };
}

export type HighlightTargets = {
  /** Prose to paint with the custom highlight. */
  ranges: Range[];
  /** Whole blocks to mark. */
  blocks: Element[];
};

const CODE_SELECTOR = ".code-block, .mermaid-block, pre";
const TABLE_SELECTOR = ".table-scroll, table";

function holds(element: Element, selector: string): boolean {
  return element.matches(selector) || element.querySelector(selector) !== null;
}

function textNodes(element: Element): Text[] {
  const walker = element.ownerDocument.createTreeWalker(
    element,
    NodeFilter.SHOW_TEXT,
  );
  const nodes: Text[] = [];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    nodes.push(node as Text);
  }
  return nodes;
}

function sentenceRange(block: Element, sentence: string): Range | undefined {
  const nodes = textNodes(block);
  const at = locateText(
    nodes.map((node) => node.data),
    sentence,
  );
  if (!at) return undefined;
  const range = block.ownerDocument.createRange();
  range.setStart(nodes[at.startIndex]!, at.startOffset);
  range.setEnd(nodes[at.endIndex]!, at.endOffset);
  return range;
}

/**
 * Resolves speech segments to what to paint in a rendered message
 * (`.markdown-rendered`, whose element children are the top-level blocks).
 * A block index that does not hold what the segment says (the text came from
 * a selection, or the message changed) is never highlighted by guesswork:
 * prose is looked for in the other blocks, and code or tables are skipped.
 */
export function resolveHighlightTargets(
  container: Element,
  segments: readonly SpeakableSegment[],
  supportsRanges: boolean,
): HighlightTargets {
  const blockElements = Array.from(container.children);
  const targets: HighlightTargets = { ranges: [], blocks: [] };
  const addBlock = (element: Element) => {
    if (!targets.blocks.includes(element)) targets.blocks.push(element);
  };
  for (const segment of segments) {
    const element = blockElements[segment.block];
    if (segment.kind === "prose") {
      if (!segment.sentence) {
        if (element) addBlock(element);
        continue;
      }
      const candidates = element
        ? [element, ...blockElements.filter((other) => other !== element)]
        : blockElements;
      for (const candidate of candidates) {
        const range = sentenceRange(candidate, segment.sentence);
        if (!range) continue;
        if (supportsRanges) targets.ranges.push(range);
        else addBlock(candidate);
        break;
      }
      continue;
    }
    const selector = segment.kind === "table" ? TABLE_SELECTOR : CODE_SELECTOR;
    if (element && holds(element, selector)) addBlock(element);
  }
  return targets;
}

type HighlightRegistry = {
  set(name: string, highlight: unknown): void;
  delete(name: string): void;
};

/** The highlight the page currently shows, so a view clears only its own. */
let paintedHighlight: unknown;

function highlightRegistry(): HighlightRegistry | undefined {
  if (typeof CSS === "undefined" || typeof Highlight === "undefined")
    return undefined;
  return (CSS as unknown as { highlights?: HighlightRegistry }).highlights;
}

/** Paints `segments` in `root`'s rendered Markdown; returns a function that clears them. */
export function paintReadAloud(
  root: Element,
  segments: readonly SpeakableSegment[],
): () => void {
  const container = root.querySelector(".markdown-rendered");
  if (!container) return () => {};
  const registry = highlightRegistry();
  const { ranges, blocks } = resolveHighlightTargets(
    container,
    segments,
    Boolean(registry),
  );
  if (registry && ranges.length) {
    paintedHighlight = new Highlight(...ranges);
    registry.set(READ_ALOUD_HIGHLIGHT_NAME, paintedHighlight);
  }
  const owned = registry && ranges.length ? paintedHighlight : undefined;
  for (const block of blocks)
    block.setAttribute(READ_ALOUD_BLOCK_ATTRIBUTE, "");
  return () => {
    // Another view may have painted since: leave its highlight alone.
    if (owned && paintedHighlight === owned) {
      registry?.delete(READ_ALOUD_HIGHLIGHT_NAME);
      paintedHighlight = undefined;
    }
    for (const block of blocks)
      block.removeAttribute(READ_ALOUD_BLOCK_ATTRIBUTE);
  };
}
