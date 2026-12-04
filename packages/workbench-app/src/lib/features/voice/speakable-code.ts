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
