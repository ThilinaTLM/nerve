import assert from "node:assert/strict";
import test from "node:test";
import type { AccessSession } from "@nervekit/contracts/access";
import { resolveAccessScreen } from "./access-routing";

function session(overrides: Partial<AccessSession> = {}): AccessSession {
  return {
    authenticated: false,
    principal: "none",
    secureTransport: true,
    pairingAvailable: true,
    legacyBearerSeen: false,
    ...overrides,
  };
}

test("authenticated sessions open the app", () => {
  assert.equal(
    resolveAccessScreen(session({ authenticated: true, principal: "device" })),
    "app",
  );
});

test("unauthenticated visitors pair by default", () => {
  assert.equal(resolveAccessScreen(session()), "pair");
});

test("plaintext transport blocks everything", () => {
  const s = session({
    pairingAvailable: false,
    pairingBlockedReason: "plaintext_transport",
  });
  assert.equal(resolveAccessScreen(s), "blocked");
});
