import assert from "node:assert/strict";
import { test } from "node:test";
import type { GitProjectReadError } from "@nervekit/contracts/git";
import { GitReadNotices } from "./git-read-notices.js";

const error = (
  repo: string,
  category = "corrupt",
  message = "Repository data looks corrupt or unsupported.",
): GitProjectReadError => ({ repo, category, message, retryable: false });

function fixture() {
  const reported: Array<{ id: string; title: string; message?: string }> = [];
  const removed: string[] = [];
  const notices = new GitReadNotices(
    {
      reportNotice: (notice) => void reported.push(notice),
      removeNotice: (id) => void removed.push(id),
    },
    () => "PPlied",
  );
  return { notices, reported, removed };
}

void test("one notice per failing repository, cleared once it reads again", () => {
  const f = fixture();
  f.notices.report("p", [error("pplied-api"), error("x", "limit_exceeded")]);
  assert.deepEqual(
    f.reported.map((notice) => notice.title),
    ["Couldn't read pplied-api"],
  );

  // Another repository's change does not re-report an unchanged notice.
  f.notices.report("p", [error("pplied-api"), error("pplied-db", "io")]);
  assert.deepEqual(
    f.reported.map((notice) => notice.title),
    ["Couldn't read pplied-api", "Couldn't read pplied-db"],
  );

  f.notices.report("p", [error("pplied-db", "io")]);
  assert.deepEqual(f.removed, [f.reported[0].id]);
  f.notices.report("p", []);
  assert.deepEqual(f.removed, [f.reported[0].id, f.reported[1].id]);
});
