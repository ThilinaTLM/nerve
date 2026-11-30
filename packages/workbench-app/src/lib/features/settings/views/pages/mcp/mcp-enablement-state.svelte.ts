import type { McpServerRow } from "@nervekit/contracts/mcp";
import { LayeredAgentState } from "$lib/application/agent-configuration/layered-agent-state.svelte";
import type { ScopedAgentState } from "$lib/application/agent-configuration/scoped-agent-state.svelte";
import type { SettingsLayer } from "$lib/presentation/settings";
import { applyLayerChange } from "../../shared/layer-change";
import {
  mcpEnabledPointer,
  mcpEnablementLayers,
  mcpRenameChange,
  mcpUnusedDecisions,
} from "./mcp-enablement";

/**
 * The layered Enabled switches of MCP servers, shared by the list and a
 * server's page: the user's agent settings and, with a project open, the
 * project's. The owner calls `connect` during initialisation.
 */
export class McpEnablementState extends LayeredAgentState {
  layers(row: McpServerRow) {
    return mcpEnablementLayers({
      entry: row.entry,
      name: row.name,
      user: this.user.overrides,
      project: this.layered ? this.project.overrides : undefined,
      projectOwned: row.scope === "project",
    });
  }

  async change(row: McpServerRow, layer: SettingsLayer, next: boolean) {
    const write = async (
      editor: ScopedAgentState,
      choice: boolean | undefined,
    ) => {
      if (choice === undefined)
        await editor.save({}, [mcpEnabledPointer(row.name)]);
      else
        await editor.save({ mcpServers: { servers: { [row.name]: choice } } });
    };
    await applyLayerChange({
      value: this.layers(row).value,
      layer,
      next,
      writeUser: (choice) => write(this.user, choice),
      writeProject: (choice) => write(this.project, choice),
    });
  }

  /** Decisions saved for server names that are not listed, per layer. */
  unused(rows: readonly McpServerRow[]) {
    const names = rows.map((row) => row.name);
    const result: { layer: SettingsLayer; name: string; enabled: boolean }[] =
      [];
    for (const [layer, editor] of this.#editors())
      for (const decision of mcpUnusedDecisions(editor.overrides, names))
        result.push({ layer, ...decision });
    return result;
  }

  async clearUnused(
    entries: readonly { layer: SettingsLayer; name: string }[],
  ) {
    for (const [layer, editor] of this.#editors()) {
      const names = entries.filter((entry) => entry.layer === layer);
      if (names.length)
        await editor.save(
          {},
          names.map((entry) => mcpEnabledPointer(entry.name)),
        );
    }
  }

  /**
   * Moves the decisions for a renamed server to its new name, so it keeps its
   * on/off state: the user's for a user server, and the open project's unless
   * that file is locked.
   */
  async rename(row: McpServerRow, to: string) {
    for (const [layer, editor] of this.#editors()) {
      if (layer === "user" && row.scope === "project") continue;
      if (layer === "project" && this.locked) continue;
      const move = mcpRenameChange(editor.overrides, row.name, to);
      if (move) await editor.save(move.changes, move.resets);
    }
  }

  #editors(): [SettingsLayer, ScopedAgentState][] {
    return this.layered
      ? [
          ["user", this.user],
          ["project", this.project],
        ]
      : [["user", this.user]];
  }
}
