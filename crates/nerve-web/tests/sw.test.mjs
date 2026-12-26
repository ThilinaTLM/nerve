// `node --test crates/nerve-web/tests/sw.test.mjs`
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const source = readFileSync(
  fileURLToPath(new URL("../sw.js", import.meta.url)),
  "utf8",
);

function load() {
  const listeners = {};
  const shown = [];
  const self = {
    location: { href: "https://host/sw.js" },
    addEventListener: (type, listener) => (listeners[type] = listener),
    registration: {
      showNotification: async (title, options) =>
        shown.push({ title, ...options }),
    },
  };
  vm.runInNewContext(source, { self, URL, URLSearchParams });
  const push = (payload) =>
    listeners.push({ data: { json: () => payload }, waitUntil: () => {} });
  return { push, shown };
}

test("a sub-agent's request names it and opens its conversation", () => {
  const { push, shown } = load();
  push({
    type: "attention",
    reason: "input",
    inputKind: "plan_review",
    subAgentTitle: "Research",
    projectName: "nerve",
    conversationTitle: "Fix it",
    conversationId: "conv_1",
    openConversationId: "conv_2",
  });
  assert.equal(shown[0].title, "Research · plan ready for review");
  assert.equal(shown[0].body, "nerve · Fix it");
  assert.equal(shown[0].tag, "conv_1");
  assert.equal(shown[0].data.conversationId, "conv_2");
});

test("a payload of another shape shows nothing", () => {
  const { push, shown } = load();
  push({ type: "attention", reason: "other" });
  assert.equal(shown.length, 0);
});
