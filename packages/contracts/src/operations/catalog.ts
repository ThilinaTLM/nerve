import { activityOperationDefinitions } from "../domains/activity/activity-operations.js";
import { promptSuggestionsOperationDefinitions } from "../domains/prompt-suggestions/operations.js";
import { scopedProfileOperationDefinitions } from "../domains/agent-configuration/profile-management.js";
import { conversationChannelOperations } from "../domains/core/channel.js";
import { projectsOperationDefinitions } from "../domains/projects/operations.js";
import { maintenanceOperationDefinitions } from "../domains/maintenance/maintenance-operations.js";
import { extensionOperationDefinitions } from "../domains/extensions/extension-operations.js";
import { extensionUiOperationDefinitions } from "../domains/extensions/extension-ui-operations.js";
import { backgroundJobsOperationDefinitions } from "../domains/background-jobs/background-jobs-operations.js";
import { packsOperationDefinitions } from "../domains/packs/packs-operations.js";
import { speechOperationDefinitions } from "../domains/speech/speech-operations.js";
import { transcriptionOperationDefinitions } from "../domains/transcription/transcription-operations.js";
import { mcpOperationDefinitions } from "../domains/mcp/mcp-operations.js";
import { z } from "zod";
export type { OperationDefinition, OperationKind } from "./definition.js";
import { authOperationDefinitions } from "../domains/auth/operations.js";
import { completionsOperationDefinitions } from "../domains/completions/operations.js";
import { filesystemOperationDefinitions } from "../domains/filesystem/operations.js";
import { gitOperationDefinitions } from "../domains/git/operations.js";
import { logsOperationDefinitions } from "../domains/logs/operations.js";
import { providersOperationDefinitions } from "../domains/providers/operations.js";
import { scratchNotesOperationDefinitions } from "../domains/scratch-notes/operations.js";
import { settingsOperationDefinitions } from "../domains/settings/operations.js";
import { statusOperationDefinitions } from "../domains/status/operations.js";
import { storageOperationDefinitions } from "../domains/storage/operations.js";
import { launchDefinitionOperationDefinitions } from "../domains/launch-definitions/operations.js";
import { launchesOperationDefinitions } from "../domains/launches/operations.js";
import { usageOperationDefinitions } from "../domains/usage/operations.js";
import { accessOperationDefinitions } from "../domains/access/push.js";

const methodDefinitions = [
  ...conversationChannelOperations,
  ...projectsOperationDefinitions,
  ...promptSuggestionsOperationDefinitions,
  ...scopedProfileOperationDefinitions,
  ...extensionOperationDefinitions,
  ...extensionUiOperationDefinitions,
  ...mcpOperationDefinitions,
  ...maintenanceOperationDefinitions,
  ...activityOperationDefinitions,
  ...backgroundJobsOperationDefinitions,
  ...packsOperationDefinitions,
  ...speechOperationDefinitions,
  ...transcriptionOperationDefinitions,
  ...authOperationDefinitions,
  ...completionsOperationDefinitions,
  ...filesystemOperationDefinitions,
  ...gitOperationDefinitions,
  ...logsOperationDefinitions,
  ...providersOperationDefinitions,
  ...scratchNotesOperationDefinitions,
  ...settingsOperationDefinitions,
  ...statusOperationDefinitions,
  ...storageOperationDefinitions,
  ...launchDefinitionOperationDefinitions,
  ...launchesOperationDefinitions,
  ...usageOperationDefinitions,
  ...accessOperationDefinitions,
] as const;

const methods = methodDefinitions.map((definition) => definition.method);
if (new Set(methods).size !== methods.length) {
  throw new Error("Duplicate operation method in the Protocol v1 catalog");
}

type CatalogOperationDefinition = (typeof methodDefinitions)[number];
export type OperationName = CatalogOperationDefinition["method"];
export type OperationDefinitionFor<M extends OperationName> = Extract<
  CatalogOperationDefinition,
  { readonly method: M }
>;
export type OperationParams<M extends OperationName> = z.input<
  OperationDefinitionFor<M>["paramsSchema"]
>;
export type OperationResult<M extends OperationName> = z.output<
  OperationDefinitionFor<M>["resultSchema"]
>;

export const operationNameSchema = z.enum(
  methods as [OperationName, ...OperationName[]],
);
export const operationKindSchema = z.enum([
  "read",
  "mutation",
  "accepted_async",
]);

const definitionMap = new Map<OperationName, CatalogOperationDefinition>(
  methodDefinitions.map((definition) => [definition.method, definition]),
);

export function operationDefinition<M extends OperationName>(
  method: M,
): OperationDefinitionFor<M> {
  const definition = definitionMap.get(method);
  if (!definition) throw new Error(`Unknown operation: ${method}`);
  return definition as OperationDefinitionFor<M>;
}

export function operationParamsSchema<M extends OperationName>(
  method: M,
): OperationDefinitionFor<M>["paramsSchema"] {
  return operationDefinition(method)
    .paramsSchema as OperationDefinitionFor<M>["paramsSchema"];
}

export function operationResultSchema<M extends OperationName>(
  method: M,
): OperationDefinitionFor<M>["resultSchema"] {
  return operationDefinition(method)
    .resultSchema as OperationDefinitionFor<M>["resultSchema"];
}

export function parseOperationParams<M extends OperationName>(
  method: M,
  input: unknown,
): OperationParams<M> {
  return operationParamsSchema(method).parse(input) as OperationParams<M>;
}

export function parseOperationResult<M extends OperationName>(
  method: M,
  input: unknown,
): OperationResult<M> {
  return operationResultSchema(method).parse(input) as OperationResult<M>;
}

export function allOperationDefinitions(): readonly CatalogOperationDefinition[] {
  return methodDefinitions;
}
