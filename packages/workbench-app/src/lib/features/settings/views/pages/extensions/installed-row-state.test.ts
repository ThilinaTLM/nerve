import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { ExtensionCatalogEntry } from "@nervekit/contracts/extensions";
import { installedRowState } from "./installed-row-state";

const waiting = (patch: Partial<ExtensionCatalogEntry> = {}) =>
  ({
    state: "pending_consent",
    diagnostics: [],
    ...patch,
  }) as unknown as ExtensionCatalogEntry;

describe("installedRowState", () => {
  it("keeps the reason visible on a row that waits for review", () => {
    const row = installedRowState(waiting());
    assert.equal(row.muted, false);
    assert.ok(row.problem);
  });

  it("mutes a declined row, which has only its badge", () => {
    assert.deepEqual(installedRowState(waiting({ trustState: "declined" })), {
      problem: undefined,
      muted: true,
    });
  });
});
