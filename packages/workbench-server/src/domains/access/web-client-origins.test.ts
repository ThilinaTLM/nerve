import assert from "node:assert/strict";
import { test } from "node:test";
import { isWebClientOrigin } from "./web-client-origins.js";

void test("a web client is on this machine or configured", () => {
  const env = {
    NERVE_ALLOWED_ORIGINS: "https://nerve.example/, https://b.test",
  };
  for (const origin of [
    "http://127.0.0.1:3750",
    "http://localhost:1",
    "http://[::1]:3750",
    "https://nerve.example",
    "https://b.test",
  ])
    assert.equal(isWebClientOrigin(origin, env), true, origin);
  for (const origin of [
    undefined,
    "null",
    "http://127.evil.example",
    "http://localhost.evil.example",
    "http://nerve.example",
    "https://nerve.example:8443",
    "file://localhost",
  ])
    assert.equal(isWebClientOrigin(origin, env), false, origin);
});
