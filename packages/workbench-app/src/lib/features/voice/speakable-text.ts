import {
  parseMarkdownTree,
  type MarkdownTreeNode,
} from "@nervekit/ui-kit/renderers/markdown/markdown-render";

/**
 * Markdown → plain speakable prose for read aloud. Speech engines read every
 * character they get, so structure is turned into sentences: headings and
 * list items stand alone, code blocks, commands and tables are explained the
 * way a person would point at them on screen, inline code identifiers are
 * split into words, and symbols and units become words. The result
 * has one sentence group per line, each ending in punctuation so the server's
 * sentence splitter can stream it sentence by sentence.
 */

import { classifyCode } from "./speakable-code";
import { cleanProse, sayAcronyms, urlHost } from "./speakable-prose";

type Node = MarkdownTreeNode;

/** Tables up to this size are read row by row; larger ones are described. */
const SMALL_TABLE_MAX_ROWS = 6;
const SMALL_TABLE_MAX_COLUMNS = 4;
const SMALL_TABLE_MAX_CELL_CHARS = 40;

const DIAGRAM_LANGUAGES = new Set([
  "mermaid",
  "plantuml",
  "puml",
  "graphviz",
  "dot",
  "d2",
]);

const LANGUAGE_NAMES: Record<string, string> = {
  ts: "TypeScript",
  tsx: "TypeScript",
  typescript: "TypeScript",
  js: "JavaScript",
  jsx: "JavaScript",
  mjs: "JavaScript",
  cjs: "JavaScript",
  javascript: "JavaScript",
  py: "Python",
  python: "Python",
  rs: "Rust",
  rust: "Rust",
  go: "Go",
  golang: "Go",
  java: "Java",
  kt: "Kotlin",
  kotlin: "Kotlin",
  swift: "Swift",
  rb: "Ruby",
  ruby: "Ruby",
  php: "PHP",
  c: "C",
  h: "C",
  cpp: "C plus plus",
  "c++": "C plus plus",
  cc: "C plus plus",
  hpp: "C plus plus",
  cs: "C sharp",
  csharp: "C sharp",
  sh: "Shell",
  bash: "Shell",
  zsh: "Shell",
  shell: "Shell",
  console: "Shell",
  shellsession: "Shell",
  powershell: "PowerShell",
  ps1: "PowerShell",
  sql: "SQL",
  json: "JSON",
  jsonc: "JSON",
  json5: "JSON",
  yaml: "YAML",
  yml: "YAML",
  toml: "TOML",
  xml: "XML",
  html: "HTML",
  css: "CSS",
  scss: "SCSS",
  svelte: "Svelte",
  vue: "Vue",
  md: "Markdown",
  markdown: "Markdown",
  diff: "Diff",
  patch: "Diff",
  dockerfile: "Dockerfile",
  makefile: "Makefile",
  lua: "Lua",
  dart: "Dart",
  scala: "Scala",
  zig: "Zig",
  ini: "INI",
  graphql: "GraphQL",
  proto: "Protobuf",
  text: "Text",
  txt: "Text",
  plaintext: "Text",
  ascii: "Text",
};

/** What a line of speech is, for highlighting what is being read. */
export type SpeakableKind = "prose" | "code" | "diagram" | "table";

/**
 * Where a stretch of the speakable text comes from in the rendered message:
 * `[start, end)` are character offsets into the speakable text, `block` is
 * the index of the top-level rendered block (an element child of the
 * Markdown container). Prose carries the visible source `sentence`; code,
 * diagrams and tables are read as a summary, so only their block is known.
 */
export type SpeakableSegment = {
  start: number;
  end: number;
  block: number;
  kind: SpeakableKind;
  sentence?: string;
};

/** A heading of the rendered document: its top-level block and visible text. */
export type SpeakableHeading = { block: number; text: string };

export type SpeakableReading = {
  text: string;
  segments: SpeakableSegment[];
  /** Top-level headings in document order (for "which section is being read"). */
  headings: SpeakableHeading[];
};

export type SpeakableReadingOptions = {
  /**
   * The Markdown renders with `frontmatter` on (file previews): a leading YAML
   * block is one rendered element that is not read. Block indexes count it.
   */
  frontmatter?: boolean;
};

/** `remark-frontmatter` YAML: `---` fences at the very start of the file. */
const FRONTMATTER = /^---[ \t]*\r?\n(?:([\s\S]*?)\r?\n)?---[ \t]*(?:\r?\n|$)/;

/**
 * Splits a leading frontmatter block off. `blocks` is how many rendered
 * elements it takes up: none when it is empty (the renderer drops it).
 */
function splitFrontmatter(markdown: string): { body: string; blocks: number } {
  const match = FRONTMATTER.exec(markdown);
  if (!match) return { body: markdown, blocks: 0 };
  return {
    body: markdown.slice(match[0].length),
    blocks: match[1]?.trim() ? 1 : 0,
  };
}

/** A line of speech with what it was made from. */
type Line = {
  text: string;
  kind: SpeakableKind;
  /** Visible source text of prose, to find it in the rendered message. */
  source?: string;
};

/** Top-level Markdown nodes the renderer does not turn into an element. */
const UNRENDERED_TYPES = new Set([
  "html",
  "definition",
  "yaml",
  "footnoteDefinition",
]);

/** Converts a Markdown message into speakable prose. */
export function speakableText(markdown: string): string {
  return speakableReading(markdown).text;
}

/**
 * Converts a whole Markdown message into speakable prose plus the segments
 * that map it back to the rendered message.
 */
export function speakableReading(
  markdown: string,
  options: SpeakableReadingOptions = {},
): SpeakableReading {
  const { body, blocks: frontmatterBlocks } = options.frontmatter
    ? splitFrontmatter(markdown)
    : { body: markdown, blocks: 0 };
  if (!body.trim()) return { text: "", segments: [], headings: [] };
  const root = parseMarkdownTree(body);
  const parts: string[] = [];
  const segments: SpeakableSegment[] = [];
  const headings: SpeakableHeading[] = [];
  let cursor = 0;
  let blockIndex = frontmatterBlocks - 1;
  for (const node of root.children ?? []) {
    if (UNRENDERED_TYPES.has(node.type)) continue;
    blockIndex += 1;
    if (node.type === "heading") {
      const heading = collapseSpaces(visibleText(node));
      if (heading) headings.push({ block: blockIndex, text: heading });
    }
    for (const line of block(node)) {
      const text = finishSentence(line.text);
      if (!text) continue;
      segments.push(...lineSegments(line, text, cursor, blockIndex));
      parts.push(text);
      cursor += text.length + 1;
    }
  }
  return { text: parts.join("\n"), segments, headings };
}

const SENTENCE_BREAK = /(?<=[.!?])\s+/;

function lineSegments(
  line: Line,
  text: string,
  offset: number,
  blockIndex: number,
): SpeakableSegment[] {
  const whole: SpeakableSegment = {
    start: offset,
    end: offset + text.length,
    block: blockIndex,
    kind: line.kind,
  };
  if (line.kind !== "prose") return [whole];
  const sources = collapseSpaces(line.source ?? "")
    .split(SENTENCE_BREAK)
    .filter(Boolean);
  if (!sources.length) return [whole];
  const spoken: { start: number; end: number }[] = [];
  let from = 0;
  for (const sentence of text.split(SENTENCE_BREAK)) {
    const start = text.indexOf(sentence, from);
    spoken.push({ start, end: start + sentence.length });
    from = start + sentence.length;
  }
  return spoken.map(({ start, end }, index) => ({
    start: offset + start,
    end: offset + end,
    block: blockIndex,
    kind: "prose",
    sentence: sources[sourceIndex(index, spoken, text.length, sources)]!,
  }));
}

/**
 * The source sentence a spoken sentence came from: by position when both
 * have as many sentences, else by where the spoken sentence sits in the
 * line (symbols and links change how many sentences speech has).
 */
function sourceIndex(
  index: number,
  spoken: readonly { start: number; end: number }[],
  textLength: number,
  sources: readonly string[],
): number {
  if (spoken.length === sources.length) return index;
  const middle = (spoken[index]!.start + spoken[index]!.end) / 2 / textLength;
  const total = sources.reduce((sum, source) => sum + source.length, 0);
  let seen = 0;
  for (let i = 0; i < sources.length; i += 1) {
    seen += sources[i]!.length;
    if (middle <= seen / total) return i;
  }
  return sources.length - 1;
}

/**
 * Converts a transcript selection: its Markdown serialization when there is
 * one (so code and tables keep their structure), else the plain text.
 */
export function speakableSelection(selection: {
  text: string;
  markdown?: string;
}): string {
  if (selection.markdown?.trim()) return speakableText(selection.markdown);
  return selection.text
    .split(/\n\s*\n/)
    .map((paragraph) =>
      finishSentence(cleanProse(paragraph.replace(/\s+/g, " "))),
    )
    .filter(Boolean)
    .join("\n");
}

// --- Blocks ---------------------------------------------------------------

const prose = (text: string, source?: string): Line => ({
  text,
  kind: "prose",
  source,
});

function blocks(nodes: readonly Node[]): Line[] {
  return nodes.flatMap(block);
}

function block(node: Node): Line[] {
  switch (node.type) {
    case "paragraph":
    case "heading":
      return [prose(inline(node.children ?? []), visibleText(node))];
    case "list":
      return (node.children ?? []).flatMap(listItem);
    case "listItem":
      return listItem(node);
    case "blockquote": {
      const [first, ...rest] = blocks(node.children ?? []).filter((line) =>
        line.text.trim(),
      );
      return first ? [{ ...first, text: `Quote: ${first.text}` }, ...rest] : [];
    }
    case "code":
      return [
        {
          text: codeBlock(node),
          kind: DIAGRAM_LANGUAGES.has(codeLanguage(node)) ? "diagram" : "code",
        },
      ];
    case "table":
      return table(node).map((text) => ({ text, kind: "table" as const }));
    // A horizontal rule is a pause: the sentence break around it is enough.
    case "thematicBreak":
    case "html":
    case "footnoteDefinition":
    case "definition":
    case "yaml":
      return [];
    default:
      return node.children
        ? blocks(node.children)
        : [prose(cleanProse(node.value ?? ""), node.value)];
  }
}

/** The text a reader sees for an inline or block node (no Markdown syntax). */
function visibleText(node: Node): string {
  if (node.type === "break") return " ";
  if (node.type === "image") return String(node.alt ?? "");
  if (node.type === "html" || node.type === "footnoteReference") return "";
  if (node.value !== undefined) return node.value;
  return (node.children ?? []).map(visibleText).join("");
}

function listItem(node: Node): Line[] {
  const sentences = blocks(node.children ?? []).filter((line) =>
    line.text.trim(),
  );
  const prefix =
    node.checked === true ? "Done: " : node.checked === false ? "To do: " : "";
  if (!prefix) return sentences;
  const [first, ...rest] = sentences;
  return [
    { ...(first ?? prose("")), text: `${prefix}${first?.text ?? ""}` },
    ...rest,
  ];
}

const SHELL_LANGUAGES = new Set([
  "bash",
  "sh",
  "zsh",
  "fish",
  "shell",
  "console",
  "shellsession",
  "terminal",
  "powershell",
  "ps1",
  "pwsh",
  "cmd",
  "bat",
]);

const DATA_LANGUAGES: Record<string, string> = {
  json: "JSON",
  jsonc: "JSON",
  json5: "JSON",
  yaml: "YAML",
  yml: "YAML",
  toml: "TOML",
  ini: "INI",
  env: "env",
  dotenv: "env",
  xml: "XML",
};

/** Up to this many non-empty lines, a code example is "short". */
const SHORT_EXAMPLE_MAX_LINES = 10;

/** A code block is pointed at, not read: one sentence saying what it shows. */
function codeLanguage(node: Node): string {
  return String(node.lang ?? "")
    .trim()
    .toLowerCase();
}

function codeBlock(node: Node): string {
  const lang = codeLanguage(node);
  const lines = (node.value ?? "")
    .split("\n")
    .filter((line) => line.trim()).length;
  if (DIAGRAM_LANGUAGES.has(lang)) return "There's a diagram on screen.";
  if (SHELL_LANGUAGES.has(lang))
    return lines > 1
      ? "There are commands to run on screen."
      : "There's a command to run on screen.";
  if (lang === "diff" || lang === "patch")
    return "There's a code change on screen.";
  const data = DATA_LANGUAGES[lang];
  if (data)
    return `There's ${/^[aeiou]/i.test(data) ? "an" : "a"} ${data} snippet on screen.`;
  const name = LANGUAGE_NAMES[lang];
  if (!name || name === "Text") return "There's a code example on screen.";
  return lines <= SHORT_EXAMPLE_MAX_LINES
    ? `There's a short ${name} example on screen.`
    : `There's ${/^[AEIOU]/.test(name) ? "an" : "a"} ${name} example on screen.`;
}

// --- Tables ---------------------------------------------------------------

type Cell = { text: string; plain: boolean };

/**
 * Tables are explained the way a person would: first what the table relates
 * ("The table lists power for each type."), then each row as a short
 * sentence. Tables too large or too rich to walk through are described.
 */
function table(node: Node): string[] {
  const rows: Cell[][] = (node.children ?? []).map((row) =>
    (row.children ?? []).map((cell) => ({
      text: inline(cell.children ?? []).trim(),
      plain: isPlainCell(cell),
    })),
  );
  const [header = [], ...body] = rows;
  const columns = Math.max(0, ...rows.map((row) => row.length));
  const headers = Array.from(
    { length: columns },
    (_, index) => header[index]?.text ?? "",
  );
  const small =
    body.length > 0 &&
    body.length <= SMALL_TABLE_MAX_ROWS &&
    columns >= 2 &&
    columns <= SMALL_TABLE_MAX_COLUMNS &&
    headers.some(Boolean) &&
    rows.every((row) =>
      row.every(
        (cell) => cell.plain && cell.text.length <= SMALL_TABLE_MAX_CELL_CHARS,
      ),
    );
  if (!small) return [describeTable(headers, body.length)];

  const labels = headers.map(
    (text, index) => headerName(text) || `column ${index + 1}`,
  );
  // A first column of row numbers labels rows; the rest are its values.
  const numbered =
    /^#?$/.test(headers[0]!.trim()) &&
    body.every((row) => /^#?\d*$/.test(row[0]?.text ?? ""));
  const valueColumns = labels
    .slice(1)
    .map((label, index) => ({ label, index: index + 1 }));
  const subject = numbered ? "row" : labels[0]!;
  const intro = `The table lists ${listPhrase(valueColumns.map((column) => column.label))} for each ${subject}.`;
  const sentences = body.map((row, rowIndex) => {
    const label = numbered ? `Row ${rowIndex + 1}` : (row[0]?.text ?? "");
    const values = valueColumns
      .map(({ label: column, index }) => {
        const value = row[index]?.text ?? "";
        if (!value) return "";
        // Two columns read as "Steam: coal."; wider ones name each value.
        return columns === 2 && !numbered
          ? lowerPlainWords(value)
          : `${column} ${lowerPlainWords(value)}`;
      })
      .filter(Boolean);
    if (!values.length) return label ? `${label}.` : "";
    return label ? `${label}: ${values.join(", ")}.` : `${values.join(", ")}.`;
  });
  return [[intro, ...sentences.filter(Boolean)].join(" ")];
}

/** Cells holding only text, emphasis, links or short inline code. */
function isPlainCell(cell: Node): boolean {
  return (cell.children ?? []).every(function plain(child: Node): boolean {
    switch (child.type) {
      case "text":
      case "inlineCode":
      case "break":
        return true;
      case "emphasis":
      case "strong":
      case "delete":
      case "link":
        return (child.children ?? []).every(plain);
      default:
        return false;
    }
  });
}

/**
 * A column header as spoken mid-sentence: brackets ("Result [V]", "Script
 * (first attempt)"), number signs and trailing punctuation ("Worked?") are
 * dropped, so the header reads as a plain name.
 */
function headerName(header: string): string {
  return lowerPlainWords(
    collapseSpaces(
      header.replace(/\([^)]*\)|\[[^\]]*\]/g, " ").replace(/#/g, " "),
    ).replace(/[\s.,;:!?]+$/, ""),
  );
}

/**
 * Lowercases text read mid-sentence when it is safe: a capitalized word
 * followed only by lowercase words ("Size", "Coal", "Overhead wire"). Anything
 * else keeps its case: acronyms and mixed case (URL, macOS), several capitals
 * (New York), digits (Apache 2.0). A single capitalized proper noun (Kokoro)
 * is lowercased too; that is harmless when spoken.
 */
function lowerPlainWords(text: string): string {
  return /^[A-Z][a-z]+(?: (?:[a-z][a-z'-]*|I))*$/.test(text)
    ? text[0]!.toLowerCase() + text.slice(1)
    : text;
}

const TABLE_DESCRIBE_MAX_HEADERS = 4;

function describeTable(headers: readonly string[], rows: number): string {
  const rowText = `${rows} ${rows === 1 ? "row" : "rows"}`;
  const names = headers.map(headerName).filter(Boolean);
  if (!names.length) return `There's a table on screen with ${rowText}.`;
  const listed =
    names.length > TABLE_DESCRIBE_MAX_HEADERS
      ? `${names.slice(0, TABLE_DESCRIBE_MAX_HEADERS).join(", ")} and more`
      : listPhrase(names);
  return `There's a table on screen with ${rowText}, comparing ${listed}.`;
}

function listPhrase(items: readonly string[]): string {
  if (items.length <= 1) return items[0] ?? "";
  return `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`;
}

// --- Inline ---------------------------------------------------------------

// Code spans pointed at rather than read; resolved per sentence in `inline`.
const COMMAND_MARK = "\u0001command\u0001";
const CODE_MARK = "\u0001code\u0001";
const COMMAND_RUN_MARK = "\u0001commands\u0001";

function inline(nodes: readonly Node[]): string {
  return collapseSpaces(
    nodes
      .map(inlineNode)
      .join("")
      .split(/(?<=[.!?])\s+/)
      .map(resolveCodeMarks)
      .join(" "),
  );
}

const ANY_MARK = `(?:${COMMAND_MARK}|${CODE_MARK})`;
/** Between code spans of one list: "`a`, `b` and `c`", "`a` · `b`", "`a`/`b`". */
const MARK_SEPARATOR = String.raw`(?:\s*[,;/…]\s*(?:(?:…|and|or)\s*)?|\s+(?:and|or)\s+)`;
/** Several code spans in a row are pointed at once. */
const MARK_RUN = new RegExp(
  `${ANY_MARK}(?:${MARK_SEPARATOR}${ANY_MARK})+`,
  "g",
);
const POINTER = `(?:${ANY_MARK}|${COMMAND_RUN_MARK})`;
/** A bracket holding only code says nothing when spoken: "100 (`[+100 more]`)". */
const POINTER_ONLY_BRACKET = new RegExp(`\\s*\\(\\s*${POINTER}\\s*\\)`, "g");
/** An article the pointer already has: "a `x[0]` footer" → "the code shown footer". */
const ARTICLE_BEFORE_POINTER = new RegExp(
  `\\b(?:an?|the)\\s+(?=${POINTER})`,
  "gi",
);

/**
 * In one sentence, the first command is "the command shown" and later ones
 * "another command shown"; other code is "the code shown". A run of code
 * spans (joined by commas, "and", "or", slashes) is one pointer: "the
 * commands shown" when all are commands, else "the code shown".
 */
function resolveCodeMarks(sentence: string): string {
  let next = sentence
    .replace(MARK_RUN, (run) =>
      run.includes(CODE_MARK) ? CODE_MARK : COMMAND_RUN_MARK,
    )
    .replace(POINTER_ONLY_BRACKET, "")
    .replace(ARTICLE_BEFORE_POINTER, "");
  let commands = 0;
  next = next.replaceAll(COMMAND_MARK, () =>
    commands++ === 0 ? "the command shown" : "another command shown",
  );
  return next
    .replaceAll(COMMAND_RUN_MARK, "the commands shown")
    .replaceAll(CODE_MARK, "the code shown");
}

function inlineNode(node: Node): string {
  switch (node.type) {
    case "text":
      return cleanProse(node.value ?? "");
    case "inlineCode": {
      const reading = classifyCode(node.value ?? "");
      if (reading.kind === "words") return reading.text;
      return reading.kind === "command" ? COMMAND_MARK : CODE_MARK;
    }
    case "break":
      return " ";
    case "link":
      return linkText(node);
    case "image":
      return cleanProse(String(node.alt ?? ""));
    case "html":
    case "footnoteReference":
    case "imageReference":
      return "";
    default:
      return node.children
        ? inline(node.children)
        : cleanProse(node.value ?? "");
  }
}

function linkText(node: Node): string {
  const url = String(node.url ?? "");
  const label = plainText(node).trim();
  if (url.startsWith("mailto:")) return label;
  if (!label || isSameAsUrl(label, url)) {
    const host = urlHost(url);
    return host ? `a link to ${host}` : "a link";
  }
  return inline(node.children ?? []);
}

function plainText(node: Node): string {
  if (node.value !== undefined) return node.value;
  return (node.children ?? []).map(plainText).join("");
}

function isSameAsUrl(label: string, url: string): boolean {
  const strip = (value: string) =>
    value
      .replace(/^[a-z][a-z0-9+.-]*:\/\//i, "")
      .replace(/\/+$/, "")
      .toLowerCase();
  return strip(label) === strip(url) || /^[a-z][a-z0-9+.-]*:\/\//i.test(label);
}

// --- Prose ----------------------------------------------------------------

function collapseSpaces(text: string): string {
  return text
    .replace(/\s+/g, " ")
    .replace(/\s+([.,;:!?])/g, "$1")
    .trim();
}

/** Ends a sentence with punctuation the server's splitter recognizes. */
function finishSentence(text: string): string {
  const sentence = collapseSpaces(sayAcronyms(text))
    // A short tag ("[V]", "[J]") is noise once defined: "[V] = verified".
    .replace(/\s*\[[A-Z]{1,3}\](?!\s+means\b)/g, "")
    // "the `src/` folder" reads "src folder folder" otherwise.
    .replace(/\bfolder (?=(?:folder|directory)\b)/g, "")
    .replace(
      /(^|[.!?]\s+)(the|another) (?=(?:code|commands?) shown)/g,
      (_, before: string, word: string) =>
        `${before}${word[0]!.toUpperCase()}${word.slice(1)} `,
    );
  if (!sentence || !/[\p{L}\p{N}]/u.test(sentence)) return "";
  // A sentence may end inside quotes or brackets: `He said "done."`.
  if (/[.!?…][)\]"'”’»]*$/.test(sentence)) return sentence;
  return `${sentence.replace(/\s*[,;:\-–—]+$/, "")}.`;
}
