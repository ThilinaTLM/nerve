import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { assessShellCommand } from "../../src/policy/shell/assessment.js";

describe("shell assessment labels", () => {
  const cases = {
    read: [
      "ls\npwd",
      "ls\n",
      "ls;\npwd",
      "ls &&\n# next\n\nwc -l f",
      "ls \\\n -l",
      "ls *",
      "ls &>/dev/null",
      "ls >| /dev/null",
      "cat 'a\nrm x'",
      'cat "a\\"\nrm x"',
      "cat $'a\\'\nrm x'",
      "ls # a; rm x",
      "ls a#b",
    ],
    command: [
      "ls\nrm x",
      "ls # a\nrm x",
      "ls # it's\nrm x",
      "ls a#b\nrm x",
      "ls a#b; rm x",
      "ls\\ # a\nrm x",
      "ls # '\ncat `rm x`",
      "ls ;; wc",
      "ls ;& wc",
      "ls |& wc",
      "cat << EOF\nrm x\nEOF",
      "cat <> f",
      "cat <& 0",
      "ls >| f",
      "ls &> f",
      "ls &>> f",
      "r? ls",
      "ls\n* x",
      "ls | r*",
    ],
    destructive: ["ls\nrm -rf x"],
  } as const;

  for (const [risk, commands] of Object.entries(cases)) {
    it(`labels ${risk} commands`, () => {
      for (const command of commands) {
        assert.equal(assessShellCommand(command).risk, risk, command);
      }
    });
  }
});
