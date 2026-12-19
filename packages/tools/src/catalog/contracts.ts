import type {
  ToolExecutionKind,
  ToolGroupName,
  ToolName,
  ToolTrait,
} from "@nervekit/contracts/tools";
import type { ToolRisk } from "@nervekit/contracts/permissions";
import type { ToolView } from "@nervekit/extension-api";
import type { Static, TObject } from "typebox";
import type {
  ToolExecutionContext,
  ToolExecutionResult,
} from "../execution/execution-context.js";
import type { AgentResultPolicy } from "../result-projection/types.js";
import type { ToolPermissionMetadata } from "./permission-metadata.js";

export type CoreToolExecutionMode = "sequential" | "parallel";
export type ToolArgumentRiskClassifier = (
  args: Record<string, unknown>,
) => ToolRisk;
export type ToolExecutor = (
  args: Record<string, unknown>,
  context: ToolExecutionContext,
) => Promise<ToolExecutionResult>;

export type ToolPermissionTargetDescriptor =
  | {
      kind: "path";
      access: "read" | "write";
      scope: "exact" | "tree";
      arguments: readonly string[];
      defaultValue?: string;
    }
  | { kind: "web_host"; argument: string }
  | { kind: "command_segments"; argument: string };

interface ToolDefinitionBase<TParams extends TObject = TObject> {
  name: ToolName;
  label: string;
  description: string;
  parameters: TParams;
  normalizeArguments?: (args: unknown) => Static<TParams>;
  /**
   * Tool-specific text for invalid (already normalized) arguments. Return undefined to
   * fall back to the generic schema-error text. Only called when the schema check fails.
   */
  describeArgumentErrors?: (args: unknown) => string | undefined;
  executionMode?: CoreToolExecutionMode;
  group: ToolGroupName;
  baseRisk: ToolRisk;
  traits: readonly ToolTrait[];
  classifyRisk?: ToolArgumentRiskClassifier;
  /**
   * For a tool whose classification needs asynchronous work (`quick_script`
   * asks extension code what its calls are authorized as). The caller awaits it
   * before policy evaluation and passes the result as `argumentRisk` of the
   * normalized request; `classifyRisk` stays for synchronous classifiers.
   */
  classifyRiskAsync?: (args: Record<string, unknown>) => Promise<ToolRisk>;
  permission?: {
    durableAllow: "never" | "tool" | "target";
    targets?: readonly ToolPermissionTargetDescriptor[];
  };
  /** The extension that contributes the tool (`id`), absent for core tools; the Tools page groups by it. */
  extension?: { id: string; name: string; view: ToolView };
  /** Permission metadata of a tool the core manifest does not know (extension tools). */
  permissionMetadata?: ToolPermissionMetadata;
  /** Host/model-only semantic result projection policy; never exposed publicly. */
  agentResult?: AgentResultPolicy;
}

export interface LocalToolDefinition<
  TParams extends TObject = TObject,
> extends ToolDefinitionBase<TParams> {
  executionKind: "local";
  executor: ToolExecutor;
}

export interface HostToolDefinition<
  TParams extends TObject = TObject,
> extends ToolDefinitionBase<TParams> {
  executionKind: "host";
  executor?: never;
}

export type ToolDefinition<TParams extends TObject = TObject> =
  | LocalToolDefinition<TParams>
  | HostToolDefinition<TParams>;

export function isLocalToolDefinition(
  definition: ToolDefinition,
): definition is LocalToolDefinition {
  return definition.executionKind === "local";
}

export function isHostToolDefinition(
  definition: ToolDefinition,
): definition is HostToolDefinition {
  return definition.executionKind === "host";
}

export function defineTool<const T extends ToolDefinition>(definition: T): T {
  return Object.freeze({
    ...definition,
    traits: Object.freeze([...definition.traits]),
    ...(definition.agentResult
      ? { agentResult: Object.freeze({ ...definition.agentResult }) }
      : {}),
  }) as unknown as T;
}

export type ToolDefinitionMetadata = {
  group: ToolGroupName;
  executionKind: ToolExecutionKind;
  baseRisk: ToolRisk;
  traits: readonly ToolTrait[];
};
