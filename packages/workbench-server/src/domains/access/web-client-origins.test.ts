import assert from "node:assert/strict";
import { test } from "node:test";
import { isWebClientOrigin } from "./web-client-origins.js";

void test("any web page may be a client, but not frames, files or extensions", () => {
  for (const origin of [
    "http://127.0.0.1:3750",
    "https://pc.tail1.ts.net:8443",
  ])
    assert.equal(isWebClientOrigin(origin), true, origin);
  for (const origin of [
    undefined,
    "null",
    "file://localhost",
    "chrome-extension://abc",
    "http://",
  ])
    assert.equal(isWebClientOrigin(origin), false, origin);
});
