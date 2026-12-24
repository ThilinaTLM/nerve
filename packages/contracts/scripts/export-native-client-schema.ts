/**
 * Exports the contracts the native (GPUI) client uses as one JSON Schema
 * document, written to the path given as the first argument. The
 * `nerve-contracts` crate's build script (packages/nerve-gpui) runs it and
 * generates its Rust types from the output; nothing generated is checked in.
 *
 * Named schemas become `definitions`; operations map a method to the
 * definition names of its params and result.
 */
import { writeFile } from "node:fs/promises";
import { resolve } from "node:path";
import { z } from "zod";
import {
  credentialKeyResponseSchema,
  encryptedSecretEnvelopeSchema,
  oauthFlowInfoSchema,
} from "../src/domains/auth/auth.js";
import { extensionTargetSchema } from "../src/domains/extensions/extension-operations.js";
import {
  operationParamsSchema,
  operationResultSchema,
  type OperationName,
} from "../src/operations/catalog.js";
import { conversationChannelEventSchemas } from "../src/domains/core/channel.js";
import {
  activitySchema,
  activityUpdatedEventSchema,
} from "../src/domains/activity/activity.js";
import {
  conversationSchema,
  conversationSnapshotSchema,
  conversationSummarySchema,
} from "../src/domains/core/conversation.js";
import {
  eventTreeNodeSchema,
  transferredConversationEventSchema,
} from "../src/domains/core/event.js";
import { liveDeltaSchema } from "../src/domains/core/live.js";
import { projectSchema } from "../src/domains/core/project.js";
import { queuedInputSchema } from "../src/domains/core/input.js";
import { asyncBashSchema } from "../src/domains/core/async-bash.js";
import { compactionOperationSchema } from "../src/domains/core/compaction-operation.js";
import { modelInfoSchema } from "../src/domains/models/models.js";
import { subscriptionUsageSchema } from "../src/domains/usage/usage.js";
import { configurationDecidedEventSchema } from "../src/domains/configuration/events.js";
import { configurationResourceSchema } from "../src/domains/configuration/resource.js";
import {
  configurationReviewSchema,
  configurationReviewTargetSchema,
} from "../src/domains/configuration/review.js";
import { trustStateSchema } from "../src/domains/core/trust-state.js";
import { mcpTargetSchema } from "../src/domains/mcp/schemas.js";
import { settingsSchema } from "../src/domains/settings/settings.js";
import {
  serverLifecycleDiscardableSchema,
  serverLifecycleSchema,
} from "../src/domains/status/lifecycle.js";
import {
  upgradeReportListSchema,
  upgradeReportLossSchema,
  upgradeReportSchema,
  upgradeReportSetAsideSchema,
} from "../src/domains/status/upgrade-report.js";
import { settingsHealthSchema } from "../src/domains/settings/settings-health.js";
import {
  accessAuditEventSchema,
  accessSessionSchema,
  listDevicesResponseSchema,
  pairingCodeSchema,
} from "../src/domains/access/access.js";
import { tunnelStatusSchema } from "../src/domains/access/tunnel.js";
import { backgroundJobsChangedEventSchema } from "../src/domains/background-jobs/background-jobs.js";
import {
  maintenanceOperationSchema,
  maintenanceUpdatedEventSchema,
} from "../src/domains/maintenance/maintenance.js";
import {
  storageCategoryKeySchema,
  storageCategoryUsageSchema,
  storageCleanupRequestSchema,
  storageCleanupTargetSchema,
  storageCleanupTargetUsageSchema,
  storageUsageResponseSchema,
} from "../src/domains/storage/storage.js";
import { applicationConfigurationSnapshotSchema } from "../src/domains/settings/application-configuration.js";
import {
  packsChangedEventSchema,
  packStateSchema,
} from "../src/domains/packs/packs.js";
import {
  speechChangedEventSchema,
  speechSynthesizeRequestSchema,
} from "../src/domains/speech/speech.js";
import {
  speechStreamErrorSchema,
  speechStreamHeaderSchema,
} from "../src/domains/speech/speech-stream.js";
import { gitWorkspaceChangedEventSchema } from "../src/domains/git/git-workspace.js";
import { githubPrChangedEventSchema } from "../src/domains/git/events.js";
import {
  githubChecksSummarySchema,
  githubPrCommitSchema,
  githubPrConversationSchema,
  githubPrCoreSchema,
  githubPrFileDiffResponseSchema,
  githubPrFileSchema,
  githubPrOverviewSchema,
  githubPrSchema,
  githubPrSnapshotSchema,
} from "../src/domains/git/git.js";
import {
  filesystemFileQuerySchema,
  filesystemFileResponseSchema,
  filesystemFileSaveRequestSchema,
} from "../src/domains/filesystem/filesystem.js";
import { filesystemProjectChangedEventSchema } from "../src/domains/filesystem/events.js";
import { statusResponseSchema } from "../src/domains/status/status.js";
import { toolCallSchema } from "../src/domains/core/tool-call.js";
import { storedToolResultSchema } from "../src/domains/core/event.js";
import {
  bashResultDetailsSchema,
  editOperationResultDetailsSchema,
  findResultDetailsSchema,
  grepResultDetailsSchema,
  pythonResultDetailsSchema,
  toolOutputArtifactSchema,
  toolOutputLimitsSchema,
  truncationDetailsSchema,
  webFetchResultDetailsSchema,
  writeResultDetailsSchema,
} from "../src/domains/tools/tool-results.js";
import { quickScriptResultDetailsSchema } from "../src/domains/tools/quick-script.js";
import { extensionToolResultDetailsSchema } from "../src/domains/extensions/tool-display.js";
import {
  nerveMessageSchema,
  peerDescriptorSchema,
} from "../src/wire/envelope.js";
import { protocolErrorDataSchema } from "../src/wire/errors.js";
import { eventBatchDataSchema } from "../src/wire/event-stream.js";
import { eventNotifyDataSchema } from "../src/wire/notifications.js";
import {
  protocolRequestDataSchema,
  protocolResponseDataSchema,
} from "../src/wire/rpc.js";
import {
  goodbyeDataSchema,
  heartbeatDataSchema,
  helloDataSchema,
  readyDataSchema,
  welcomeDataSchema,
} from "../src/wire/session.js";
import {
  streamSubscriptionSetDataSchema,
  streamSubscriptionUpdatedDataSchema,
} from "../src/wire/subscriptions.js";

/** Operations the native client calls. Add a method here to get its types. */
const operations = [
  "project.list",
  "project.create",
  "project.delete",
  "conversation.list",
  "conversation.create",
  "conversation.getSnapshot",
  "conversation.getHistory",
  "conversation.getEventsSince",
  "conversation.getTree",
  "conversation.continue",
  "conversation.stop",
  // Conversations panel: rename, pin, mark done, clear a failure; delete
  "conversation.update",
  "conversation.delete",
  "input.submit",
  "input.cancel",
  // Composer: pickers, capabilities, queue, context and completions
  "model.list",
  "permissionRuleSet.list",
  "skill.list",
  "agentConfiguration.get",
  "agentConfiguration.save",
  "agentConfiguration.getEffective",
  "agentConfiguration.resolveProject",
  "conversationDefaults.get",
  "conversationDefaults.save",
  "conversation.previewAgentProfile",
  "conversation.setAgentProfile",
  "conversation.compact",
  "conversation.getUsage",
  "conversation.previewSystemPrompt",
  "conversation.forcePush",
  // Transcript run activity and compaction notices
  "conversation.retryResponse",
  "conversation.cancelCompaction",
  "asyncBash.cancel",
  "asyncBash.logs",
  "completion.slash.list",
  // Tool cards and transcript actions
  "toolCall.getDetails",
  "interaction.resolve",
  "conversation.fork",
  "conversation.selectHead",
  // Extension tools' declared card views
  "tool.list",
  // Workbench channel (`/ws/workbench`)
  "agentProfiles.list",
  "auth.providers.list",
  "completion.search",
  "completion.select",
  "promptSuggestion.listForProject",
  "transcription.status",
  "activity.list",
  "activity.cancel",
  "activity.retry",
  "activity.dismiss",
  "activity.clear",
  "activity.deleteConversation",
  // Status bar: subscription usage, git branch, launches, release check
  "usage.subscription.get",
  "git.workspace.watch.sync",
  "git.workspace.watch.clear",
  "git.workspace.snapshot.get",
  "launch.list",
  "status.latestRelease.get",
  // Launch output tabs
  "launch.get",
  "launch.logs",
  // Files and Git Changes panels
  "filesystem.locations.get",
  "filesystem.directories.list",
  "filesystem.directories.create",
  "filesystem.project.entries.list",
  "filesystem.project.entries.create",
  "filesystem.project.entries.move",
  "filesystem.project.entries.copy",
  "filesystem.project.entries.delete",
  "filesystem.project.entries.trash",
  "filesystem.project.monitor.sync",
  "filesystem.project.monitor.clear",
  "filesystem.project.refresh",
  "filesystem.project.paths.search",
  "filesystem.project.content.search",
  "git.project.files.status.get",
  "git.workspace.refresh",
  "git.file.stage",
  "git.file.unstage",
  "git.file.discard",
  "git.file.diff.get",
  // Branch picker
  "git.branches.list",
  "git.branch.create",
  "git.branch.switch",
  "git.branch.delete",
  // Pull Requests panel and pull request tabs
  "github.pr.snapshot.get",
  "github.pr.watch.sync",
  "github.pr.watch.clear",
  "github.pr.refresh",
  "github.pr.initial.get",
  "github.pr.core.get",
  "github.pr.conversation.get",
  "github.pr.overview.get",
  "github.pr.commits.get",
  "github.pr.checks.get",
  "github.pr.files.get",
  "github.pr.file.diff.get",
  "github.pr.merge",
  "git.operation.start",
  "git.worktree.remove",
  // Git panel
  "git.repo.detail.get",
  "git.operation.cancel",
  "git.operation.bulk.start",
  "git.stash.create",
  "git.stash.apply",
  "git.stash.drop",
  "git.worktree.create",
  // Launches panel: runs, saved definitions, folders and their placement
  "launch.startDefinition",
  "launch.cancel",
  "launch.restart",
  "launch.delete",
  "launch.prune",
  "launchDefinition.list",
  "launchDefinition.create",
  "launchDefinition.update",
  "launchDefinition.delete",
  "launchFolder.create",
  "launchFolder.rename",
  "launchFolder.delete",
  "launchCatalog.move",
  "project.configuration.health",
  "project.configuration.resolve",
  // Scratch Notes panel
  "scratchNote.list",
  "scratchNote.create",
  "scratchNote.update",
  "scratchNote.delete",
  // Reviews: what waits for the user, the review dialog
  "configuration.attention",
  "configuration.review",
  "configuration.decide",
  // Settings
  "settings.get",
  "settings.update",
  // Whether someone is using this client, so paired phones are not pushed
  "access.presence.report",
  "agentConfiguration.reload",
  // Settings › MCP servers; `mcp.changed` arrives on the workbench channel
  "mcp.servers.list",
  "mcp.servers.save",
  "mcp.servers.remove",
  "mcp.servers.test",
  "mcp.servers.disconnect",
  // Settings Tools page: what extensions add to tools
  "extensions.get",
  "accounts.list",
  // Settings › Extensions and the accounts on an extension's page
  "extensions.save",
  "extensions.reset",
  "extensions.trustProject",
  "extensions.reload",
  "extensions.ui.contributions",
  "accounts.save",
  "accounts.delete",
  "accounts.signIn",
  "accounts.test",
  "accounts.health.list",
  // Settings › Accounts
  "accounts.move",
  "accounts.duplicate",
  "accounts.clearCredentials",
  // Settings › Providers: custom providers and models
  "providerCatalog.get",
  "providerCatalog.custom.upsert",
  "providerCatalog.custom.delete",
  "providerCatalog.model.upsert",
  "providerCatalog.model.delete",
  // Settings › Storage and its cleanup, Jobs, Advanced, Remote access, Read aloud
  "storage.usage.get",
  "storage.cleanup",
  "maintenance.get",
  "maintenance.cancel",
  "applicationConfiguration.get",
  "applicationConfiguration.update",
  "backgroundJobs.list",
  "backgroundJobs.runNow",
  "speech.status",
  "speech.unload",
  "transcription.unload",
  "packs.list",
  "packs.install",
  "packs.cancel",
  "packs.remove",
  // Settings › Permissions
  "permission.configuration.get",
  "permission.rule.save",
  "permission.rule.delete",
  // Settings › Agent profiles and Sub-agents
  "agentProfiles.read",
  "agentProfiles.save",
  "agentProfiles.reset",
  "agentConfiguration.repairPreview",
  "agentConfiguration.repairApply",
  // Settings › Suggestions
  "promptSuggestion.statuses.list",
  "promptSuggestion.projectFile.trust",
  "promptSuggestion.enabled.update",
  "promptSuggestion.create",
  // Settings › General › Titles
  "conversationTitles.test",
] as const satisfies readonly OperationName[];

/** Notifications the native client handles, by event type. */
const notifications = [
  "conversation.changed",
  "conversation.deleted",
  "conversation.head",
  "conversation.live",
  "conversation.toolCall",
  "conversation.queue",
  "conversation.asyncBash",
  "conversation.compaction",
  "agentConfiguration.changed",
  "conversationDefaults.changed",
] as const satisfies readonly (keyof typeof conversationChannelEventSchemas)[];

const settingsUpdatedSchema = z.object({ settings: settingsSchema });
const mcpChangedSchema = z.object({ scope: mcpTargetSchema });
const accountChangedSchema = z.object({
  kind: z.string(),
  accountId: z.string(),
});

const providerChangedSchema = z.object({ provider: z.string() });

/** Workbench-channel (`/ws/workbench`) notifications: event type to payload. */
const workbenchNotifications: Record<string, z.ZodType> = {
  "maintenance.updated": maintenanceUpdatedEventSchema,
  "applicationConfiguration.updated": z.object({
    snapshot: applicationConfigurationSnapshotSchema,
  }),
  "backgroundJobs.changed": backgroundJobsChangedEventSchema,
  "speech.changed": speechChangedEventSchema,
  "packs.changed": packsChangedEventSchema,
  "access.tunnel_changed": z.object({ status: tunnelStatusSchema }),
  "activity.updated": activityUpdatedEventSchema,
  "usage.subscription.updated": subscriptionUsageSchema,
  "git.workspace.changed": gitWorkspaceChangedEventSchema,
  "filesystem.project.changed": filesystemProjectChangedEventSchema,
  "github.pr.changed": githubPrChangedEventSchema,
  "configuration.decided": configurationDecidedEventSchema,
  "settings.updated": settingsUpdatedSchema,
  "mcp.changed": mcpChangedSchema,
  "extensions.changed": z.object({ scope: extensionTargetSchema }),
  "accounts.changed": accountChangedSchema,
  "accounts.health_changed": accountChangedSchema.extend({}),
  // The model list and the connected providers changed.
  "providers.catalog_changed": providerChangedSchema,
  "auth.providers_changed": providerChangedSchema.extend({}),
};

const named: Record<string, z.ZodType> = {
  // Settings › Storage and its cleanup
  StorageUsageResponse: storageUsageResponseSchema,
  StorageCategoryUsage: storageCategoryUsageSchema,
  StorageCategoryKey: storageCategoryKeySchema,
  StorageCleanupTarget: storageCleanupTargetSchema,
  StorageCleanupTargetUsage: storageCleanupTargetUsageSchema,
  StorageCleanupRequest: storageCleanupRequestSchema,
  MaintenanceOperation: maintenanceOperationSchema,
  // Settings › Remote access (`/api/access` routes and tunnel events)
  TunnelStatus: tunnelStatusSchema,
  ListDevicesResponse: listDevicesResponseSchema,
  PairingCode: pairingCodeSchema,
  AccessSession: accessSessionSchema,
  AccessAuditEvent: accessAuditEventSchema,
  ApplicationConfigurationSnapshot: applicationConfigurationSnapshotSchema,
  // Settings › Dictation and Read aloud
  PackState: packStateSchema,
  // `POST /api/speech/synthesize`: its body and the JSON frames of the reply
  SpeechSynthesizeRequest: speechSynthesizeRequestSchema,
  SpeechStreamHeader: speechStreamHeaderSchema,
  SpeechStreamError: speechStreamErrorSchema,
  // Wire
  NerveMessage: nerveMessageSchema,
  PeerDescriptor: peerDescriptorSchema,
  HelloData: helloDataSchema,
  WelcomeData: welcomeDataSchema,
  ReadyData: readyDataSchema,
  HeartbeatData: heartbeatDataSchema,
  GoodbyeData: goodbyeDataSchema,
  RequestData: protocolRequestDataSchema,
  ResponseData: protocolResponseDataSchema,
  ErrorData: protocolErrorDataSchema,
  EventBatchData: eventBatchDataSchema,
  EventNotifyData: eventNotifyDataSchema,
  SubscriptionSetData: streamSubscriptionSetDataSchema,
  SubscriptionUpdatedData: streamSubscriptionUpdatedDataSchema,
  // Domain
  Project: projectSchema,
  Conversation: conversationSchema,
  ConversationSummary: conversationSummarySchema,
  ConversationSnapshot: conversationSnapshotSchema,
  ConversationEvent: transferredConversationEventSchema,
  EventTreeNode: eventTreeNodeSchema,
  LiveDelta: liveDeltaSchema,
  ToolCall: toolCallSchema,
  QueuedInput: queuedInputSchema,
  AsyncBash: asyncBashSchema,
  CompactionOperation: compactionOperationSchema,
  ModelInfo: modelInfoSchema,
  // Pull requests: shared by the snapshot, the tabs and the card
  GithubPr: githubPrSchema,
  GithubChecksSummary: githubChecksSummarySchema,
  GithubPrCore: githubPrCoreSchema,
  GithubPrConversation: githubPrConversationSchema,
  GithubPrOverview: githubPrOverviewSchema,
  GithubPrCommit: githubPrCommitSchema,
  GithubPrFile: githubPrFileSchema,
  GithubPrFileDiff: githubPrFileDiffResponseSchema,
  GithubPrSnapshot: githubPrSnapshotSchema,
  Activity: activitySchema,
  // Trust decisions and settings
  TrustState: trustStateSchema,
  ConfigurationResource: configurationResourceSchema,
  ConfigurationReviewTarget: configurationReviewTargetSchema,
  ConfigurationReviewDetail: configurationReviewSchema,
  Settings: settingsSchema,
  // Account secrets and sign-in (`/api/auth/…`)
  CredentialKey: credentialKeyResponseSchema,
  EncryptedSecretEnvelope: encryptedSecretEnvelopeSchema,
  OAuthFlowInfo: oauthFlowInfoSchema,
  // `GET /api/settings/health` (the bell's settings notices)
  SettingsHealth: settingsHealthSchema,
  // `GET`/`PUT /api/filesystem/file` (the file tab)
  FilesystemFileQuery: filesystemFileQuerySchema,
  FilesystemFileResponse: filesystemFileResponseSchema,
  FilesystemFileSaveRequest: filesystemFileSaveRequestSchema,
  // `GET /api/client-config`'s `status` (the status bar's daemon popover)
  StatusResponse: statusResponseSchema,
  // `GET /api/lifecycle` and `GET /api/storage/upgrade-reports`
  ServerLifecycle: serverLifecycleSchema,
  ServerLifecycleDiscardable: serverLifecycleDiscardableSchema,
  UpgradeReport: upgradeReportSchema,
  UpgradeReportList: upgradeReportListSchema,
  UpgradeReportLoss: upgradeReportLossSchema,
  UpgradeReportSetAside: upgradeReportSetAsideSchema,
  // Tool results: `StoredToolResult` is the envelope of a stored result
  // preview; the details decode per tool.
  StoredToolResult: storedToolResultSchema,
  ToolOutputLimits: toolOutputLimitsSchema,
  ToolOutputArtifact: toolOutputArtifactSchema,
  TruncationDetails: truncationDetailsSchema,
  BashResultDetails: bashResultDetailsSchema,
  PythonResultDetails: pythonResultDetailsSchema,
  EditOperationResultDetails: editOperationResultDetailsSchema,
  WriteResultDetails: writeResultDetailsSchema,
  GrepResultDetails: grepResultDetailsSchema,
  FindResultDetails: findResultDetailsSchema,
  WebFetchResultDetails: webFetchResultDetailsSchema,
  QuickScriptResultDetails: quickScriptResultDetailsSchema,
  ExtensionToolResultDetails: extensionToolResultDetailsSchema,
};

function pascal(name: string): string {
  return name
    .split(/[._-]/)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join("");
}

const registry = z.registry<{ id: string }>();
const idOf = new Map<z.ZodType, string>();
function register(id: string, schema: z.ZodType): string {
  const existing = idOf.get(schema);
  if (existing) return existing;
  registry.add(schema, { id });
  idOf.set(schema, id);
  return id;
}

for (const [id, schema] of Object.entries(named)) register(id, schema);

const operationTable: Record<string, { params: string; result: string }> = {};
for (const method of operations) {
  operationTable[method] = {
    params: register(
      `${pascal(method)}Params`,
      operationParamsSchema(method) as z.ZodType,
    ),
    result: register(
      `${pascal(method)}Result`,
      operationResultSchema(method) as z.ZodType,
    ),
  };
}

const notificationTable: Record<string, string> = {};
for (const type of notifications) {
  notificationTable[type] = register(
    `${pascal(type)}Notice`,
    conversationChannelEventSchemas[type] as z.ZodType,
  );
}
for (const [type, schema] of Object.entries(workbenchNotifications)) {
  notificationTable[type] = register(`${pascal(type)}Notice`, schema);
}

const exported = z.toJSONSchema(registry, {
  target: "draft-7",
  io: "output",
  unrepresentable: "any",
  uri: (id) => `#/definitions/${id}`,
});

/**
 * Anonymous shared schemas land in a synthetic `__shared` document. The only
 * ones in this set are recursive `z.json()` values, which a consumer models as
 * any JSON, so their refs become `{}`.
 */
function inlineShared(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(inlineShared);
  if (value === null || typeof value !== "object") return value;
  const record = value as Record<string, unknown>;
  if (typeof record.$ref === "string" && record.$ref.includes("__shared")) {
    return {};
  }
  return Object.fromEntries(
    Object.entries(record).map(([key, child]) => [key, inlineShared(child)]),
  );
}

const definitions: Record<string, unknown> = {};
for (const [id, schema] of Object.entries(exported.schemas)) {
  if (id === "__shared") continue;
  const rest: Record<string, unknown> = { ...schema };
  delete rest.$schema;
  delete rest.$id;
  definitions[id] = inlineShared(rest);
}

const document = {
  $schema: "http://json-schema.org/draft-07/schema#",
  title: "Nerve native client contracts",
  "x-operations": operationTable,
  "x-notifications": notificationTable,
  definitions,
};

const target = process.argv[2];
if (!target) {
  throw new Error("Usage: export-native-client-schema.ts <output.json>");
}
const output = resolve(target);
await writeFile(output, `${JSON.stringify(document, null, 2)}\n`);
console.log(
  `Wrote ${Object.keys(definitions).length} definitions to ${output}`,
);
