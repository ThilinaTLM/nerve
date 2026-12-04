/**
 * How inline code is spoken: identifiers and file names as words, commands
 * and other code pointed at ("the command shown", "the code shown").
 */

/** A single code token longer than this is "the code shown". */
const INLINE_CODE_MAX_CHARS = 40;

const PATH_SEGMENT = /^[\w.@+-]+$/;
/** `a.b.c`, optionally called with plain arguments: `track_gauge_mm(standard=True)`. */
const IDENTIFIER_CALL =
  /^([A-Za-z_$][\w$-]*(?:\.[A-Za-z_$][\w$-]*)*)(?:\([\w$.,'"=:-]*\))?$/;
const CLI_FLAG = /^--?[A-Za-z][\w-]*$/;
const NUMBER = /^\d+(?:\.\d+)*$/;
/** A plain word, optionally ending in light punctuation: "ok,", "Failed:". */
const PROSE_WORD = /^[A-Za-z][a-z']*[,.:;!?]?$/;
/** An ellipsis standing for "the rest" (`return …`). */
const ELLIPSIS = /^(?:…|\.\.\.)$/;
/** Quoted output read as words is at most this many words. */
const PROSE_MAX_WORDS = 8;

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
  if (/^(?:""|''|``)$/.test(value))
    return { kind: "words", text: "an empty string" };
  const tokens = value.split(/\s+/);
  const prose = proseWords(tokens);
  if (prose !== undefined && !isCommand(value, tokens))
    return { kind: "words", text: prose };
  if (tokens.length > 1) {
    return { kind: isCommand(value, tokens) ? "command" : "code" };
  }
  // A directory (trailing slash) is named as a folder.
  if (/[/\\]$/.test(value) && isPath(value))
    return { kind: "words", text: `${fileName(value)} folder` };
  if (isPath(value)) return { kind: "words", text: fileName(value) };
  if (value.length > INLINE_CODE_MAX_CHARS) return { kind: "code" };
  if (NUMBER.test(value)) return { kind: "words", text: value };
  // A flag on its own (`--slot`) is read as its name.
  if (CLI_FLAG.test(value))
    return { kind: "words", text: identifierWords(value.replace(/^-+/, "")) };
  const call = IDENTIFIER_CALL.exec(value);
  if (call) {
    return {
      kind: "words",
      text: call[1]!.split(".").map(identifierWords).join(" dot "),
    };
  }
  return { kind: "code" };
}

function isCommand(value: string, tokens: readonly string[]): boolean {
  return (
    tokens.length > 1 &&
    (value.startsWith("$ ") ||
      CLI_PROGRAMS.has(tokens[0]!) ||
      tokens.some((token) => CLI_FLAG.test(token)))
  );
}

/**
 * Quoted output or messages (`ok, no output`, `Failed:`, `return …`) read as
 * the words they are, without their trailing punctuation. Undefined when the
 * span is code, or a single bare word (identifiers are split instead).
 */
function proseWords(tokens: readonly string[]): string | undefined {
  const words = tokens.filter((token) => !ELLIPSIS.test(token));
  if (!words.length || words.length > PROSE_MAX_WORDS) return undefined;
  if (!words.every((word) => PROSE_WORD.test(word))) return undefined;
  if (tokens.length === 1 && /[a-z']$/i.test(tokens[0]!)) return undefined;
  return words.join(" ").replace(/[,.:;!?]+$/, "");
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
 * "get URL". Short all-capital parts stay acronyms (the pronunciation step
 * knows many and spells the rest); a plural one is spelled ("I Ds"); long
 * ones read as words.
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
      /^[A-Z]{2,4}\uE000$/.test(word)
        ? spellLetters(word)
        : /^[A-Z]{2,4}$/.test(word)
          ? word
          : word.replace("\uE000", "s").toLowerCase(),
    )
    .join(" ");
}

/** "URL" → "U R L"; a plural keeps its s on the last letter: "I Ds". */
function spellLetters(word: string): string {
  return word.split("").join(" ").replace(" \uE000", "s");
}
