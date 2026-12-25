import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { Hono } from "hono";
import type { AccessService } from "../domains/access/access-service.js";
import { legacyTokenRedirect } from "./server.js";

const access = {
  redeemLegacyToken: async () => ({ ok: true }),
  gate: { resolveClient: () => ({}) },
} as unknown as AccessService;

void describe("legacy token redirect", () => {
  void it("never redirects to another host", async () => {
    const app = new Hono();
    app.get("*", async (c) => (await legacyTokenRedirect(access, c))!);
    for (const [path, location] of [
      ["//evil.com/x?token=t&a=1", "/evil.com/x?a=1"],
      ["/\\/evil.com?token=t", "/evil.com"],
      ["/c/1?token=t", "/c/1"],
    ]) {
      const response = await app.request(`http://localhost${path}`);
      assert.equal(response.headers.get("location"), location);
    }
  });
});
