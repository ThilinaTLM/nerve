import {
  parseMarkdownTree,
  type MarkdownTreeNode,
} from "@nervekit/ui-kit/renderers/markdown/markdown-render";

/**
 * Markdown → plain speakable prose for read aloud. Speech engines read every
 * character they get, so structure is turned into sentences: headings and
 * list items stand alone, code blocks and large tables are described, inline
 * code identifiers are split into words and symbols become words. The result
 * has one sentence group per line, each ending in punctuation so the server's
 * sentence splitter can stream it sentence by sentence.
 */

type Node = MarkdownTreeNode;

/** Tables up to this size are read row by row; larger ones are described. */
const SMALL_TABLE_MAX_ROWS = 5;
const SMALL_TABLE_MAX_COLUMNS = 4;
const SMALL_TABLE_MAX_CELL_CHARS = 40;
/** Inline code longer than this is read as "code". */
const INLINE_CODE_MAX_CHARS = 40;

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

/** Converts a Markdown message into speakable prose. */
export function speakableText(markdown: string): string {
  if (!markdown.trim()) return "";
  const root = parseMarkdownTree(markdown);
  return joinSentences(blocks(root.children ?? []));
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
  return joinSentences(
    selection.text
      .split(/\n\s*\n/)
      .map((paragraph) => cleanProse(paragraph.replace(/\s+/g, " "))),
  );
}

function joinSentences(sentences: readonly string[]): string {
  return sentences
    .map((sentence) => finishSentence(sentence))
    .filter(Boolean)
    .join("\n");
}

// --- Blocks ---------------------------------------------------------------

function blocks(nodes: readonly Node[]): string[] {
  return nodes.flatMap(block);
}

function block(node: Node): string[] {
  switch (node.type) {
    case "paragraph":
    case "heading":
      return [inline(node.children ?? [])];
    case "list":
      return (node.children ?? []).flatMap(listItem);
    case "listItem":
      return listItem(node);
    case "blockquote": {
      const [first, ...rest] = blocks(node.children ?? []).filter((text) =>
        text.trim(),
      );
      return first ? [`Quote: ${first}`, ...rest] : [];
    }
    case "code":
      return [codeBlock(node)];
    case "table":
      return table(node);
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
        : [cleanProse(node.value ?? "")];
  }
}

function listItem(node: Node): string[] {
  const sentences = blocks(node.children ?? []).filter((text) => text.trim());
  const prefix =
    node.checked === true ? "Done: " : node.checked === false ? "To do: " : "";
  if (!prefix) return sentences;
  const [first, ...rest] = sentences;
  return [`${prefix}${first ?? ""}`, ...rest];
}

function codeBlock(node: Node): string {
  const lang = String(node.lang ?? "")
    .trim()
    .toLowerCase();
  if (DIAGRAM_LANGUAGES.has(lang)) return "A diagram.";
  const value = (node.value ?? "").replace(/\n+$/, "");
  const lines = value ? value.split("\n").length : 0;
  const name = languageName(lang);
  const subject = name ? `${name} code` : "Code";
  return lines > 0
    ? `${subject}, ${lines} ${lines === 1 ? "line" : "lines"}.`
    : `${subject}.`;
}

function languageName(lang: string): string | undefined {
  if (!lang) return undefined;
  const known = LANGUAGE_NAMES[lang];
  if (known) return known;
  // Unknown but word-like fence labels are read as given ("Elixir code").
  return /^[a-z][a-z0-9]*$/.test(lang) && lang.length <= 12
    ? lang[0]!.toUpperCase() + lang.slice(1)
    : undefined;
}

// --- Tables ---------------------------------------------------------------

function table(node: Node): string[] {
  const rows = (node.children ?? []).map((row) =>
    (row.children ?? []).map((cell) => ({
      text: inline(cell.children ?? []).trim(),
      plain: isPlainCell(cell),
    })),
  );
  const [header = [], ...body] = rows;
  const columns = Math.max(0, ...rows.map((row) => row.length));
  const small =
    body.length > 0 &&
    body.length <= SMALL_TABLE_MAX_ROWS &&
    columns <= SMALL_TABLE_MAX_COLUMNS &&
    rows.every((row) =>
      row.every(
        (cell) => cell.plain && cell.text.length <= SMALL_TABLE_MAX_CELL_CHARS,
      ),
    );
  if (!small) return [describeTable(header, columns, body.length)];
  const labels = header.map((cell) => columnLabel(cell.text));
  return body.map((row) => {
    const [first, ...rest] = row;
    const values = rest
      .map((cell, index) => {
        if (!cell.text) return "";
        const label = labels[index + 1];
        return label ? `${label} ${cell.text}` : cell.text;
      })
      .filter(Boolean);
    const label = first?.text ?? "";
    if (!values.length) return label;
    return label ? `${label}: ${values.join(", ")}` : values.join(", ");
  });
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

/** "Size" → "size"; acronyms and mixed-case names keep their case. */
function columnLabel(text: string): string {
  if (/^[A-Z][a-z]+(?: [a-z]+)*$/.test(text)) return text.toLowerCase();
  return text;
}

function describeTable(
  header: readonly { text: string }[],
  columns: number,
  rows: number,
): string {
  const names = header.map((cell) => cell.text).filter(Boolean);
  const columnText = `${columns} ${columns === 1 ? "column" : "columns"}`;
  const rowText = `${rows} ${rows === 1 ? "row" : "rows"}`;
  return names.length === columns && columns > 0
    ? `A table with ${columnText}, ${listPhrase(names)}, and ${rowText}.`
    : `A table with ${columnText} and ${rowText}.`;
}

function listPhrase(items: readonly string[]): string {
  if (items.length <= 1) return items[0] ?? "";
  return `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`;
}

// --- Inline ---------------------------------------------------------------

function inline(nodes: readonly Node[]): string {
  return collapseSpaces(nodes.map(inlineNode).join(""));
}

function inlineNode(node: Node): string {
  switch (node.type) {
    case "text":
      return cleanProse(node.value ?? "");
    case "inlineCode":
      return speakableCode(node.value ?? "");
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

function urlHost(url: string): string | undefined {
  try {
    const host = new URL(url).hostname.replace(/^www\./, "");
    return host || undefined;
  } catch {
    return undefined;
  }
}

// --- Inline code ----------------------------------------------------------

const PATH_SEGMENT = /^[\w.@+-]+$/;
const IDENTIFIER_CHAIN = /^[A-Za-z_$][\w$-]*(?:\.[A-Za-z_$][\w$-]*)*(?:\(\))?$/;
const CLI_FLAG = /^--?[A-Za-z][\w-]*$/;
const NUMBER = /^\d+(?:\.\d+)*$/;

/** Reads short code as words; long or symbol-heavy code becomes "code". */
export function speakableCode(code: string): string {
  const value = code.trim();
  if (!value) return "";
  if (value.length > INLINE_CODE_MAX_CHARS) return "code";
  const tokens = value.split(/\s+/);
  const words = tokens.map(codeToken);
  if (words.some((word) => word === undefined)) return "code";
  return words.join(" ");
}

function codeToken(token: string): string | undefined {
  if (NUMBER.test(token)) return token;
  if (CLI_FLAG.test(token)) return identifierWords(token.replace(/^-+/, ""));
  if (isPath(token)) return fileName(token);
  if (IDENTIFIER_CHAIN.test(token)) {
    return token
      .replace(/\(\)$/, "")
      .split(".")
      .map(identifierWords)
      .join(" dot ");
  }
  return undefined;
}

function isPath(token: string): boolean {
  if (!/[/\\]/.test(token)) return false;
  const segments = token
    .replace(/^~(?=[/\\])/, "")
    .split(/[/\\]+/)
    .filter(Boolean);
  return (
    segments.length > 0 &&
    segments.every((segment) => segment === ".." || PATH_SEGMENT.test(segment))
  );
}

/** `packages/contracts/src/settings.ts` → "settings dot ts". */
function fileName(path: string): string {
  const name =
    path
      .split(/[/\\]+/)
      .filter(Boolean)
      .at(-1) ?? "";
  return name
    .replace(/^\.+/, "")
    .split(".")
    .filter(Boolean)
    .map(identifierWords)
    .join(" dot ");
}

/**
 * Splits an identifier into spoken words: `transcriptMenuModel` →
 * "transcript menu model", `snake_case` → "snake case", `getURL` →
 * "get U R L". Short all-capital parts are spelled; long ones read as words.
 */
export function identifierWords(identifier: string): string {
  return identifier
    .replace(/[$]/g, "")
    .split(/[_\-\s]+/)
    .flatMap((part) =>
      part
        // A plural acronym stays one word: userIDs → user IDs.
        .replace(/([A-Z]{2,})s(?![a-z])/g, "$1\uE000")
        // getURL → get URL; URLParser → URL Parser; v2Api → v2 Api
        .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
        .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
        .split(" "),
    )
    .filter(Boolean)
    .map((word) =>
      /^[A-Z]{2,4}\uE000?$/.test(word)
        ? spellLetters(word)
        : word.replace("\uE000", "s").toLowerCase(),
    )
    .join(" ");
}

/** "URL" → "U R L"; a plural keeps its s on the last letter: "I Ds". */
function spellLetters(word: string): string {
  return word.split("").join(" ").replace(" \uE000", "s");
}

// --- Prose ----------------------------------------------------------------

const EMOJI =
  /(?:\p{Extended_Pictographic}|\p{Regional_Indicator}|[\u{1F3FB}-\u{1F3FF}]|\uFE0F|\u200D|\u20E3)/gu;

const SYMBOL_WORDS: readonly [RegExp, string][] = [
  [/\s*(?:->|=>|→|⇒)\s*/g, " to "],
  [/\s*(?:>=|≥)\s*/g, " at least "],
  [/\s*(?:<=|≤)\s*/g, " at most "],
  [/\s*(?:!==|!=|≠)\s*/g, " not equal to "],
  [/\s*&&\s*/g, " and "],
  [/\s*\|\|\s*/g, " or "],
];

const BARE_URL = /\b(?:https?:\/\/|www\.)[^\s<>()]+[^\s<>().,;:!?'"]/gi;

const BYTE_UNITS: Record<string, string> = {
  KB: "kilobytes",
  MB: "megabytes",
  GB: "gigabytes",
  TB: "terabytes",
};

/** Cleans plain prose: emoji dropped, symbols and bare URLs said as words. */
function cleanProse(text: string): string {
  let next = text.replace(EMOJI, "");
  next = next.replace(BARE_URL, (url) => {
    const host = urlHost(/^www\./i.test(url) ? `http://${url}` : url);
    return host ? `a link to ${host}` : "a link";
  });
  for (const [pattern, words] of SYMBOL_WORDS)
    next = next.replace(pattern, words);
  next = next.replace(
    /\b(\d+(?:\.\d+)?)\s?(KB|MB|GB|TB)\b/g,
    (_, amount: string, unit: string) => `${amount} ${BYTE_UNITS[unit]}`,
  );
  return next;
}

function collapseSpaces(text: string): string {
  return text
    .replace(/\s+/g, " ")
    .replace(/\s+([.,;:!?])/g, "$1")
    .trim();
}

/** Ends a sentence with punctuation the server's splitter recognizes. */
function finishSentence(text: string): string {
  const sentence = collapseSpaces(text);
  if (!sentence || !/[\p{L}\p{N}]/u.test(sentence)) return "";
  // A sentence may end inside quotes or brackets: `He said "done."`.
  if (/[.!?…][)\]"'”’»]*$/.test(sentence)) return sentence;
  return `${sentence.replace(/\s*[,;:\-–—]+$/, "")}.`;
}
