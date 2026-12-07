import type { GitProjectReadError } from "@nervekit/contracts/git";

const GENERIC = "Repository could not be read.";
const CORRUPT = "Repository data looks corrupt or unsupported.";

const MESSAGES: Readonly<Record<string, string>> = {
  corrupt: CORRUPT,
  unsupported: CORRUPT,
  invalid_input: CORRUPT,
  not_repository: "The folder is no longer a Git repository.",
  not_found: "The repository folder was not found.",
  io: "The repository files could not be read.",
  limit_exceeded: "Git reads are busy. Nerve will retry.",
  read: "Repository metadata could not be read.",
};

/** Categories the next read normally clears by itself: no notice for these. */
const TRANSIENT = new Set([
  "cancelled",
  "limit_exceeded",
  "isolation_required",
]);

export function isTransientGitReadError(category: string): boolean {
  return TRANSIENT.has(category);
}

/**
 * A repository read failure as shown to the user: category text plus, for
 * native reader failures only, the reader's diagnostic. Git CLI output never
 * becomes `detail` (it can carry remote URLs and credential-helper text).
 */
export function gitProjectReadError(
  repo: string,
  failure:
    | { category?: string; message?: string; retryable?: boolean }
    | undefined,
): GitProjectReadError {
  const category = failure?.category ?? "internal";
  const detail = failure?.message?.trim().slice(0, 1000);
  return {
    repo,
    category,
    message: MESSAGES[category] ?? GENERIC,
    ...(detail && detail !== GENERIC ? { detail } : {}),
    retryable: failure?.retryable ?? true,
  };
}

/** Same, from a thrown error: only native reader errors carry a category and diagnostic. */
export function gitProjectReadErrorFrom(
  repo: string,
  error: unknown,
): GitProjectReadError {
  if (
    error instanceof Error &&
    "category" in error &&
    typeof error.category === "string"
  )
    return gitProjectReadError(repo, {
      category: error.category,
      message: error.message,
      retryable:
        "retryable" in error && typeof error.retryable === "boolean"
          ? error.retryable
          : undefined,
    });
  return gitProjectReadError(repo, undefined);
}
