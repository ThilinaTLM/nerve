import assert from "node:assert/strict";
import { test } from "node:test";
import { NativeOperationError } from "@nervekit/native";
import { GitCommandError } from "../../src/git/git-errors.js";
import {
  gitProjectReadError,
  gitProjectReadErrorFrom,
} from "../../src/git/git-read-errors.js";

test("native read failures carry category text and the reader's diagnostic", () => {
  const error = gitProjectReadErrorFrom(
    "api",
    new NativeOperationError({
      category: "corrupt",
      retryable: false,
      message: 'resolve upstream: couldn\'t parse revision "origin/x"',
    }),
  );
  assert.deepEqual(error, {
    repo: "api",
    category: "corrupt",
    message: "Repository data looks corrupt or unsupported.",
    detail: 'resolve upstream: couldn\'t parse revision "origin/x"',
    retryable: false,
  });
});

test("Git CLI output and generic text never become detail", () => {
  const cli = gitProjectReadErrorFrom(
    "api",
    new GitCommandError("git fetch", 128, "fatal: https://token@host/repo"),
  );
  assert.equal(cli.detail, undefined);
  assert.equal(cli.category, "internal");
  assert.equal(
    gitProjectReadError("api", {
      category: "io",
      message: "Repository could not be read.",
    }).detail,
    undefined,
  );
});
