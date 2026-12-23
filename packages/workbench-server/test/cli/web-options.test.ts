import assert from "node:assert/strict";
import { test } from "node:test";
import {
  pageTailscalePort,
  parseWebOptions,
} from "../../src/cli/web-options.js";

test("the web command runs both parts unless told otherwise", () => {
  const plain = parseWebOptions([]);
  assert.equal(plain.command, "serve");
  assert.deepEqual(
    [plain.daemon, plain.tailscale, plain.port],
    [true, false, 3750],
  );
  const page = parseWebOptions(["--", "--no-daemon", "--port", "4000"]);
  assert.deepEqual([page.daemon, page.port], [false, 4000]);
  assert.equal(parseWebOptions(["pair", "--ttl", "300"]).ttlSeconds, 300);
});

test("mistakes are refused, not ignored", () => {
  for (const argv of [
    ["par"],
    ["pair", "now"],
    ["--no-deamon"],
    ["--port", "x"],
    ["pair", "--ttl", "301"],
  ])
    assert.throws(() => parseWebOptions(argv), undefined, argv.join(" "));
});

test("the page and the server never share a Tailscale port", () => {
  assert.equal(pageTailscalePort("https://pc.tail1.ts.net"), 8443);
  assert.equal(pageTailscalePort("https://pc.tail1.ts.net:8443"), 10_000);
  assert.equal(pageTailscalePort(undefined), 8443);
});
