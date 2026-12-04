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

type Node = MarkdownTreeNode;

/** Tables up to this size are read row by row; larger ones are described. */
const SMALL_TABLE_MAX_ROWS = 6;
const SMALL_TABLE_MAX_COLUMNS = 4;
const SMALL_TABLE_MAX_CELL_CHARS = 40;
/** A single code token longer than this is "the code shown". */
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
function codeBlock(node: Node): string {
  const lang = String(node.lang ?? "")
    .trim()
    .toLowerCase();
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

  const labels = headers.map((text, index) =>
    text ? lowerPlainWords(text) : `column ${index + 1}`,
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
 * Lowercases text read mid-sentence when it is safe: a capitalized word
 * followed only by lowercase words ("Size", "Coal", "Overhead wire"). Anything
 * else keeps its case: acronyms and mixed case (URL, macOS), several capitals
 * (New York), digits (Apache 2.0). A single capitalized proper noun (Kokoro)
 * is lowercased too; that is harmless when spoken.
 */
function lowerPlainWords(text: string): string {
  return /^[A-Z][a-z]+(?: [a-z][a-z'-]*)*$/.test(text)
    ? text[0]!.toLowerCase() + text.slice(1)
    : text;
}

const TABLE_DESCRIBE_MAX_HEADERS = 4;

function describeTable(headers: readonly string[], rows: number): string {
  const rowText = `${rows} ${rows === 1 ? "row" : "rows"}`;
  const names = headers.filter(Boolean).map(lowerPlainWords);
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

/**
 * In one sentence, the first command is "the command shown" and later ones
 * "another command shown". The first other code is "the code shown"; a later
 * one joined by "and"/"or" is dropped with its conjunction, otherwise it is
 * "the code shown" again.
 */
function resolveCodeMarks(sentence: string): string {
  let commands = 0;
  let next = sentence.replaceAll(COMMAND_MARK, () =>
    commands++ === 0 ? "the command shown" : "another command shown",
  );
  const first = next.indexOf(CODE_MARK);
  if (first < 0) return next;
  const head = next.slice(0, first + CODE_MARK.length);
  let tail = next.slice(first + CODE_MARK.length);
  tail = tail.replace(
    new RegExp(`\\s*,?\\s+(?:and|or)\\s+${CODE_MARK}`, "g"),
    "",
  );
  next = head + tail;
  return next.replaceAll(CODE_MARK, "the code shown");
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
/** `a.b.c`, optionally called with plain arguments: `track_gauge_mm(standard=True)`. */
const IDENTIFIER_CALL =
  /^([A-Za-z_$][\w$-]*(?:\.[A-Za-z_$][\w$-]*)*)(?:\([\w$.,'"=:-]*\))?$/;
const CLI_FLAG = /^--?[A-Za-z][\w-]*$/;
const NUMBER = /^\d+(?:\.\d+)*$/;

/** Programs whose name starts a command line (`ls -la`, `git status`). */
const CLI_PROGRAMS = new Set([
  "ls",
  "cd",
  "git",
  "npm",
  "pnpm",
  "npx",
  "yarn",
  "node",
  "python",
  "python3",
  "pip",
  "cargo",
  "rustc",
  "go",
  "docker",
  "kubectl",
  "curl",
  "wget",
  "make",
  "sudo",
  "rm",
  "mv",
  "cp",
  "cat",
  "grep",
  "rg",
  "find",
  "echo",
  "export",
  "chmod",
  "ssh",
  "brew",
  "apt",
  "tsc",
  "deno",
  "bun",
  "uv",
  "gh",
]);

/**
 * How one inline code span is spoken: as words (identifiers, file names,
 * numbers), or pointed at as "the command shown" / "the code shown".
 */
export type CodeReading =
  | { kind: "words"; text: string }
  | { kind: "command" }
  | { kind: "code" };

export function classifyCode(code: string): CodeReading {
  const value = code.trim();
  if (!value) return { kind: "words", text: "" };
  const tokens = value.split(/\s+/);
  if (tokens.length > 1) {
    const command =
      value.startsWith("$ ") ||
      CLI_PROGRAMS.has(tokens[0]!) ||
      tokens.some((token) => CLI_FLAG.test(token));
    return { kind: command ? "command" : "code" };
  }
  if (value.length > INLINE_CODE_MAX_CHARS) return { kind: "code" };
  if (NUMBER.test(value)) return { kind: "words", text: value };
  // A flag on its own (`--slot`) is read as its name.
  if (CLI_FLAG.test(value))
    return { kind: "words", text: identifierWords(value.replace(/^-+/, "")) };
  if (isPath(value)) return { kind: "words", text: fileName(value) };
  const call = IDENTIFIER_CALL.exec(value);
  if (call) {
    return {
      kind: "words",
      text: call[1]!.split(".").map(identifierWords).join(" dot "),
    };
  }
  return { kind: "code" };
}

/** Speaks one code span on its own (no sentence context). */
export function speakableCode(code: string): string {
  const reading = classifyCode(code);
  if (reading.kind === "words") return reading.text;
  return reading.kind === "command" ? "the command shown" : "the code shown";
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

/** Units said in full after a number: "300 km/h" → "300 kilometres per hour". */
const UNITS: Record<string, string> = {
  "km/h": "kilometres per hour",
  mph: "miles per hour",
  ms: "milliseconds",
  KB: "kilobytes",
  MB: "megabytes",
  GB: "gigabytes",
  TB: "terabytes",
  "%": "percent",
  "°C": "degrees Celsius",
  "°F": "degrees Fahrenheit",
};
const NUMBER_WITH_UNIT =
  /(\d+(?:[.,]\d+)?)\s?(km\/h|mph|ms|KB|MB|GB|TB|%|°C|°F)(?![\w/])/g;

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
    NUMBER_WITH_UNIT,
    (_, amount: string, unit: string) => `${amount} ${UNITS[unit]}`,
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
