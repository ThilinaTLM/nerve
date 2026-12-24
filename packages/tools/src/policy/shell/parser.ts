import { parse as shellParse } from "shell-quote";

export type ParseEntry = string | { op?: string; comment?: string };

const SEGMENT_SEPARATORS = ["|", "||", "&&", ";"];

function isOpEntry(entry: ParseEntry): entry is { op: string } {
  return typeof entry === "object" && typeof entry.op === "string";
}

function isCommentEntry(entry: ParseEntry): entry is { comment: string } {
  return typeof entry === "object" && typeof entry.comment === "string";
}

export function parseCommand(command: string): ParseEntry[] | null {
  try {
    const result = shellParse(command, (key: string) => `$${key}`);
    if (!Array.isArray(result)) return null;
    return result;
  } catch {
    return null;
  }
}

/**
 * Split a command at the newlines that end one, as bash does: not inside quotes,
 * not after a backslash. Comments and blank lines are removed, and a `#` inside a
 * word is escaped because `shell-quote` would read it as a comment.
 */
export function splitCommandLines(command: string): string[] {
  const lines: string[] = [];
  let line = "";
  // `$'` is bash ANSI-C quoting: unlike `'`, a backslash escapes inside it.
  let quote: "'" | '"' | "$'" | null = null;
  let wordStart = true;
  const endLine = () => {
    if (line.trim()) lines.push(line);
    line = "";
    wordStart = true;
  };

  for (let i = 0; i < command.length; i++) {
    const char = command[i];
    const next = command[i + 1];
    if (char === "\\" && quote !== "'") {
      if (next !== "\n") {
        line += char + (next ?? "");
        wordStart = false;
      }
      i++;
    } else if (quote) {
      line += char;
      if (char === (quote === '"' ? '"' : "'")) quote = null;
    } else if (char === "\n") {
      endLine();
    } else if (char === "#" && wordStart) {
      const end = command.indexOf("\n", i);
      i = (end < 0 ? command.length : end) - 1;
    } else {
      if (char === '"' || char === "'") quote = char;
      else if (char === "$" && next === "'") {
        quote = "$'";
        line += char;
        i++;
      }
      // `$#` and `${#name}` are parameters, which `shell-quote` reads itself.
      const literalHash = char === "#" && !/\$\{?$/.test(line);
      line += literalHash ? "\\#" : command[i];
      wordStart = /[\s;|&()<>]/.test(char);
    }
  }
  endLine();
  return lines;
}

/**
 * Syntax that must not be labelled read-only, beyond what
 * `hasUnsafeConstructs` and `hasUnsafeRedirects` reject.
 */
export function hasUnlabellableSyntax(entries: ParseEntry[]): boolean {
  let segmentStart = true;
  for (let i = 0; i < entries.length; i++) {
    const entry = entries[i];
    if (isCommentEntry(entry)) continue;
    const op = isOpEntry(entry) ? entry.op : undefined;
    // A glob as the command name runs whatever file it matches.
    if (op === "glob" && segmentStart) return true;
    if (op && [";;", ";;&", ";&", "|&", "<<", "<<-", "<>", "<&"].includes(op))
      return true;
    if (op && [">|", "&>", "&>>"].includes(op)) {
      if (entries[i + 1] !== "/dev/null") return true;
    }
    segmentStart = op !== undefined && SEGMENT_SEPARATORS.includes(op);
  }
  return false;
}

/** Detect $() and backtick command substitution outside single quotes. */
export function hasCommandSubstitution(command: string): boolean {
  let inSingleQuote = false;
  let inDoubleQuote = false;
  let escaped = false;

  for (let i = 0; i < command.length; i++) {
    const char = command[i];

    if (escaped) {
      escaped = false;
      continue;
    }

    if (char === "\\" && inDoubleQuote) {
      escaped = true;
      continue;
    }

    if (char === "'" && !inDoubleQuote) {
      inSingleQuote = !inSingleQuote;
      continue;
    }

    if (char === '"' && !inSingleQuote) {
      inDoubleQuote = !inDoubleQuote;
      continue;
    }

    if (!inSingleQuote) {
      if (char === "$" && command[i + 1] === "(") return true;
      if (char === "`") return true;
    }
  }

  return false;
}

export function hasUnsafeConstructs(entries: ParseEntry[]): boolean {
  for (let i = 0; i < entries.length; i++) {
    const entry = entries[i];
    if (!isOpEntry(entry)) continue;

    const op = entry.op;

    if (op === "<(" || op === ">(") return true;
    if (op === "(" || op === ")") return true;
    if (op === "<<<") return true;

    if (op === "&") {
      const next = entries[i + 1];
      if (
        i + 2 < entries.length &&
        isOpEntry(next) &&
        next.op === ">" &&
        entries[i + 2] === "/dev/null"
      ) {
        continue;
      }
      return true;
    }
  }

  return false;
}

export function hasUnsafeRedirects(entries: ParseEntry[]): boolean {
  for (let i = 0; i < entries.length; i++) {
    const entry = entries[i];
    if (!isOpEntry(entry)) continue;

    const op = entry.op;

    if (op === ">" || op === ">>") {
      const target = entries[i + 1];
      if (typeof target === "string" && target === "/dev/null") {
        i++;
        continue;
      }
      return true;
    }

    if (op === "<") return true;

    if (op === ">&") {
      const target = entries[i + 1];
      if (typeof target === "string" && /^\d$/.test(target)) {
        i++;
        continue;
      }
      return true;
    }
  }

  return false;
}

export function extractSegments(entries: ParseEntry[]): string[][] {
  const segments: string[][] = [[]];

  for (const entry of entries) {
    if (isCommentEntry(entry)) continue;

    if (typeof entry === "string") {
      segments[segments.length - 1].push(entry);
      continue;
    }

    if (!isOpEntry(entry)) continue;

    if (SEGMENT_SEPARATORS.includes(entry.op)) {
      if (segments[segments.length - 1].length > 0) segments.push([]);
    }
  }

  return segments.filter((segment) => segment.length > 0);
}
