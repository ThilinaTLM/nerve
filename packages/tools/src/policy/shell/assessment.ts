import { isReadOnlyGitInvocation } from "./git-rules.js";
import {
  hasDangerousCommandPattern,
  isBlockedCommandSegment,
} from "./plan-mode.js";
import {
  extractSegments,
  hasCommandSubstitution,
  hasUnlabellableSyntax,
  hasUnsafeConstructs,
  hasUnsafeRedirects,
  parseCommand,
  type ParseEntry,
  splitCommandLines,
} from "./parser.js";
import {
  getXargsInvokedCommandIndex,
  normalizeCommandName,
  stripEnvVarAssignments,
  unwrapCommandTokens,
} from "./wrappers.js";
import type { ShellCommandAssessment } from "../types.js";

const READ_ONLY_ROOTS = new Set([
  "cat",
  "df",
  "du",
  "fd",
  "file",
  "find",
  "grep",
  "head",
  "ls",
  "printf",
  "ps",
  "pwd",
  "rg",
  "stat",
  "tail",
  "test",
  "true",
  "false",
  "wc",
  "which",
]);

function normalizedInvocation(tokens: string[]): string[] {
  return unwrapCommandTokens(stripEnvVarAssignments(tokens));
}

function isReadOnlySegment(tokens: string[]): boolean {
  const normalized = normalizedInvocation(tokens);
  if (normalized.length === 0 || isBlockedCommandSegment(tokens)) return false;
  const root = normalizeCommandName(normalized[0] ?? "");
  if (root === "git") return isReadOnlyGitInvocation(normalized);
  if (root === "xargs") {
    const index = getXargsInvokedCommandIndex(normalized);
    return index !== undefined && isReadOnlySegment(normalized.slice(index));
  }
  return READ_ONLY_ROOTS.has(root);
}

export function assessShellCommand(command: string): ShellCommandAssessment {
  if (!command.trim())
    return unsupported("Empty commands are not treated as read-only.");
  if (hasDangerousCommandPattern(command)) {
    return {
      risk: "destructive",
      summary: "The command contains a known destructive operation.",
      segments: [],
      supported: true,
    };
  }
  const lines = splitCommandLines(command);
  // The joined lines too: a quote in a comment misleads the check of the raw text.
  if (
    hasCommandSubstitution(command) ||
    hasCommandSubstitution(lines.join("\n"))
  )
    return unsupported("Command substitution requires approval.");
  const entries = parseLines(lines);
  if (!entries?.length)
    return unsupported("The shell command could not be parsed safely.");
  if (
    hasUnsafeConstructs(entries) ||
    hasUnsafeRedirects(entries) ||
    hasUnlabellableSyntax(entries)
  ) {
    return unsupported(
      "The command uses mutating or unsupported shell syntax.",
    );
  }
  const segments = extractSegments(entries).map((tokens) => {
    const normalizedTokens = normalizedInvocation(tokens);
    const readOnly = isReadOnlySegment(tokens);
    return {
      tokens,
      normalizedTokens,
      risk: readOnly ? ("read" as const) : ("command" as const),
      reason: readOnly
        ? "Known read-only command segment."
        : "The command segment may have side effects.",
    };
  });
  const readOnly =
    segments.length > 0 && segments.every((segment) => segment.risk === "read");
  return {
    risk: readOnly ? "read" : "command",
    summary: readOnly
      ? "Every command segment is known read-only."
      : "At least one command segment may have side effects.",
    segments,
    supported: true,
  };
}

/** Each line is parsed alone, with `;` between them. */
function parseLines(lines: string[]): ParseEntry[] | null {
  const entries: ParseEntry[] = [];
  for (const line of lines) {
    const parsed = parseCommand(line);
    if (!parsed) return null;
    if (entries.length > 0) entries.push({ op: ";" });
    entries.push(...parsed);
  }
  return entries;
}

function unsupported(summary: string): ShellCommandAssessment {
  return { risk: "command", summary, segments: [], supported: false };
}
