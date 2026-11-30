import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  mcpEnablementLayers,
  mcpRenameChange,
  mcpUnusedDecisions,
} from "./mcp-enablement";

const layers = (input: Partial<Parameters<typeof mcpEnablementLayers>[0]>) =>
  mcpEnablementLayers({
    entry: {},
    user: {},
    name: "github",
    projectOwned: false,
    ...input,
  });

describe("mcpEnablementLayers", () => {
  it("is on unless the entry says otherwise", () => {
    assert.equal(layers({}).user, true);
    assert.equal(layers({ entry: { enabled: false } }).user, false);
  });

  it("lets a named choice beat the layer's defaults, and the project beat the user", () => {
    const result = layers({
      user: { mcpServers: { defaults: false, servers: { github: true } } },
      project: { mcpServers: { servers: { github: false } } },
    });
    assert.equal(result.user, true);
    assert.equal(result.project, false);
    assert.equal(result.value.project, false);
  });

  it("has no User choice for a project's own server, but inherits the user's decision", () => {
    const result = layers({
      projectOwned: true,
      user: { mcpServers: { defaults: false } },
    });
    assert.equal(result.value.user, undefined);
    assert.equal(result.value.builtinDefault, false);
    assert.equal(result.project, false);
  });
});

describe("mcpUnusedDecisions", () => {
  it("lists named decisions for servers that are not defined, not defaults", () => {
    const overrides = {
      mcpServers: { defaults: false, servers: { github: true, gone: false } },
    };
    assert.deepEqual(mcpUnusedDecisions(overrides, ["github"]), [
      { name: "gone", enabled: false },
    ]);
  });
});

describe("mcpRenameChange", () => {
  it("moves the decision to the new name", () => {
    const overrides = { mcpServers: { servers: { "a/b": false } } };
    assert.deepEqual(mcpRenameChange(overrides, "a/b", "c"), {
      changes: { mcpServers: { servers: { c: false } } },
      resets: ["/overrides/mcpServers/servers/a~1b"],
    });
  });

  it("does nothing without a named decision", () => {
    assert.equal(
      mcpRenameChange({ mcpServers: { defaults: false } }, "a", "b"),
      undefined,
    );
  });
});
