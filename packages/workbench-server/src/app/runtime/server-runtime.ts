import {
  createCredentialRefreshJob,
  reconcileCredentialNotice,
} from "../../domains/accounts/credential-refresh-job.js";
import { shutdownServerRuntime } from "./shutdown-server-runtime.js";
export { shutdownServerRuntime } from "./shutdown-server-runtime.js";
import type { ActivityService } from "../../domains/activity/activity.service.js";
import { createVoice } from "../bootstrap/create-voice.js";
import type { PackService } from "../../domains/packs/pack.service.js";
import type { SpeechService } from "../../domains/speech/speech.service.js";
import type { TranscriptionService } from "../../domains/transcription/transcription.service.js";
import { BackgroundJobService } from "../../domains/background-jobs/background-jobs.service.js";
import { BackgroundJobNotices } from "../../domains/background-jobs/background-job-notices.js";
import { MaintenanceActivityProducer } from "../../domains/activity/maintenance-activity-producer.js";
import { MaintenanceService } from "../../domains/maintenance/maintenance.service.js";
import { MaintenanceRepository } from "../../domains/maintenance/maintenance.repository.js";
import { type MaintenanceExecution } from "../../domains/maintenance/maintenance-execution.js";
import { join } from "node:path";
import { builtinModels } from "@earendil-works/pi-ai/providers/all";
import { registerManagedProvider } from "@nervekit/harness/models";
import { NerveSkillCatalog } from "../../builtin-skills/index.js";
import { allOperationDefinitions } from "@nervekit/contracts/operations";
import {
  DEFAULT_RESOURCE_LIMITS,
  type ApplicationConfigurationSnapshot,
  type ResourceLimits,
} from "@nervekit/contracts/settings";
import { createId } from "@nervekit/contracts";
import {
  type DaemonFile,
  type ManagedResourceContainmentStatus,
  type MobileHttpsInfo,
  type StatusResponse,
} from "@nervekit/contracts/status";
import {
  AuthManager,
  CredentialKeyService,
  SignInService,
} from "../../domains/auth/index.js";
import { PiAiCredentialStore } from "../../domains/auth/pi-ai-credential-store.js";
import { PiAiModelsStore } from "../../domains/auth/pi-ai-models-store.js";
import {
  agentBrowserSkillSpec,
  browserValetSkillSpec,
  CliSkillCatalog,
} from "../../core-host/cli-skills.js";
import { ProviderCatalogStore } from "../../domains/providers/index.js";
import {
  StorageCleanupExecutor,
  StorageUsageService,
} from "../../domains/storage/index.js";
import { LatestReleaseService } from "../../domains/status/latest-release-service.js";
import { SubscriptionUsageService } from "../../domains/usage/subscription-usage-service.js";
import { resolveApplicationConfiguration } from "../../infrastructure/configuration/index.js";
import {
  ApplicationLogger,
  noopPerformanceDiagnostics,
  PerformanceMetricsCollector,
} from "../../infrastructure/diagnostics/index.js";
import type { PerformanceDiagnosticsPort } from "../../core/ports/diagnostics.js";
import { WorkbenchNoticePublisher } from "../../infrastructure/events/index.js";
import {
  EncryptedFileSecretProvider,
  type SecretProvider,
} from "../../infrastructure/secrets/index.js";
import type { InitializedStorage } from "../../infrastructure/storage-bootstrap/index.js";
import type { RuntimeServices } from "../bootstrap/create-runtime-services.js";
import {
  createServerAdapterContexts,
  type ServerAdapterContexts,
} from "../../adapters/contexts.js";
import { RuntimeLifecycle } from "./runtime-lifecycle.js";
import { createTunnelRuntime } from "./tunnel-runtime.js";
import type {
  TunnelService,
  TunnelListener,
} from "../../domains/access/tunnel-service.js";
import { version } from "../version.js";
import {
  AccessService,
  accessSettingsFromSnapshot,
} from "../../domains/access/access-service.js";

export interface ServerRuntime {
  daemonId: string;
  startedAt: string;
  host: string;
  port: number;
  mobileHttps?: MobileHttpsInfo & { caCertPem: string; hosts: string[] };
  storage: InitializedStorage;
  access: AccessService;
  /** Private Tailscale Serve tunnel; applied after the app is mounted. */
  tunnel: TunnelService;
  /** Set by the daemon once the app can serve a tunnel listener. */
  setTunnelListenerFactory(
    open: (port: number | undefined) => Promise<TunnelListener>,
  ): void;
  events: WorkbenchNoticePublisher;
  logger: ApplicationLogger;
  applicationLogsEnabled: boolean;
  lifecycle: RuntimeLifecycle;
  adapterContexts: ServerAdapterContexts;
  storageUsage: StorageUsageService;
  maintenance: MaintenanceService;
  /** Register jobs before the daemon calls `start()` (after storage is ready). */
  backgroundJobs: BackgroundJobService;
  backgroundJobNotices: BackgroundJobNotices;
  /** Downloadable packs; `scan()` after storage is ready. */
  packs: PackService;
  /** Local text-to-speech engine, loaded on demand. */
  speech: SpeechService;
  /** Dictation: ChatGPT or a local model, loaded on demand. */
  transcription: TranscriptionService;
  activities: ActivityService;
  latestRelease: LatestReleaseService;
  secrets: SecretProvider;
  auth: AuthManager;
  providerCatalog: ProviderCatalogStore;
  credentialKey: CredentialKeyService;
  signIn: SignInService;
  subscriptionUsage: SubscriptionUsageService;
  nerveSkills: NerveSkillCatalog;
  agentBrowserSkills: CliSkillCatalog;
  browserValetSkills: CliSkillCatalog;
  performanceDiagnostics: PerformanceDiagnosticsPort;
  applicationConfiguration: ApplicationConfigurationSnapshot;
  resourceContainment: ManagedResourceContainmentStatus;
  dispose(): Promise<void>;
}

export interface ServerRuntimeOptions {
  applicationLogsEnabled?: boolean;
  performanceDiagnosticsEnabled?: boolean;
  applicationConfiguration?: ApplicationConfigurationSnapshot;
  resourceContainment?: ManagedResourceContainmentStatus;
  /** Identity and start time assigned by the booted listener. */
  daemonId?: string;
  startedAt?: string;
  resources?: ResourceLimits & { controlWorkConcurrency: number };
  /** Created early by the daemon so devices authenticate during storage upgrade. */
  access?: AccessService;
}

export function createServerRuntime(
  storage: InitializedStorage,
  host: string,
  port: number,
  options: ServerRuntimeOptions = {},
): ServerRuntime {
  return composeServerRuntime(storage, host, port, options).runtime;
}

/** Internal composition seam used by the server test fixture. */
export function composeServerRuntime(
  storage: InitializedStorage,
  host: string,
  port: number,
  options: ServerRuntimeOptions = {},
): {
  runtime: ServerRuntime;
  lifecycle: RuntimeLifecycle;
  services: RuntimeServices;
} {
  const performanceDiagnostics = options.performanceDiagnosticsEnabled
    ? new PerformanceMetricsCollector(
        allOperationDefinitions().map((definition) => definition.method),
      )
    : noopPerformanceDiagnostics;
  const logger = new ApplicationLogger({
    dataDir: storage.paths.home,
    source: "orchestrator",
    component: "daemon",
    level: storage.settings.logging.level,
    retentionDays: storage.settings.logging.retentionDays,
    maxBufferedLogs: storage.settings.logging.maxBufferedLogs,
    enabled: options.applicationLogsEnabled ?? false,
  });
  const events = new WorkbenchNoticePublisher();
  const secrets = new EncryptedFileSecretProvider(storage.paths.home);
  const piCredentials = new PiAiCredentialStore(secrets);
  const piModels = builtinModels({
    credentials: piCredentials,
    modelsStore: new PiAiModelsStore(
      join(storage.paths.home, "cache", "pi-ai-models.json"),
    ),
  });
  for (const provider of piModels.getProviders()) {
    registerManagedProvider(provider);
  }
  const auth = new AuthManager(secrets, {
    credentials: piCredentials,
    models: piModels,
  });
  const providerCatalog = new ProviderCatalogStore(storage);
  const credentialKey = new CredentialKeyService();
  const signIn = new SignInService(auth, events);
  const subscriptionUsage = new SubscriptionUsageService({
    auth,
    events,
    cacheDir: join(storage.paths.home, "cache", "usage"),
  });
  const nerveSkills = new NerveSkillCatalog();
  const agentBrowserSkills = new CliSkillCatalog(agentBrowserSkillSpec);
  const browserValetSkills = new CliSkillCatalog(browserValetSkillSpec);
  const { lifecycle, services } = RuntimeLifecycle.compose({
    storage,
    events,
    auth,
    secrets,
    subscriptionUsage,
    logger,
    nerveSkills,
    agentBrowserSkills,
    browserValetSkills,
    providerCatalog,
    performanceDiagnostics,
    resources: options.resources ?? {
      ...DEFAULT_RESOURCE_LIMITS,
      controlWorkConcurrency: 4,
    },
  });
  const storageUsage = new StorageUsageService({
    paths: storage.paths,
    getSource: () => ({
      listConversations: () => services.coreStorage.conversations.listAll(),
    }),
  });
  const latestRelease = new LatestReleaseService();
  const storageCleanup = new StorageCleanupExecutor({
    paths: storage.paths,
    usage: storageUsage,
    getOperations: () => ({
      pruneConversationsAcrossProjects: (request, execution) =>
        pruneConversationsAcrossProjects(services, request, execution),
    }),
  });
  const activities = services.activities;
  const maintenanceActivities = new MaintenanceActivityProducer(
    activities,
    (id) => maintenance.cancel(id),
  );
  const maintenance = new MaintenanceService({
    repository: new MaintenanceRepository(),
    publish: (operation) => {
      maintenanceActivities.report(operation);
      return events.publish("maintenance.updated", { operation });
    },
    getProject: (id) => {
      const project = services.conversationCore.projects.get(id);
      if (!project) throw new Error("Project not found");
      return project;
    },
    reserveProject: () => () => undefined,
    warn: (error) => logger.warn("Maintenance failed", { error }),
    execute: async (request, execution) => {
      if (request.kind === "storage_cleanup")
        return storageCleanup.execute(request.parameters, execution);
      if (request.kind === "delete_project") {
        await services.conversationCore.projects.delete(request.projectId);
        return;
      }
      const result = await pruneConversationsAcrossProjects(
        services,
        request.parameters,
        execution,
        request.projectId,
      );
      await execution.report({
        removedConversationCount: result.removedConversationCount,
      });
    },
  });
  const { packs, speech, transcription } = createVoice({
    storage,
    events,
    logger,
    activities,
    auth,
  });
  const backgroundJobNotices = new BackgroundJobNotices(activities);
  const backgroundJobs = new BackgroundJobService({
    onChanged: (job) =>
      events.publishBestEffort("backgroundJobs.changed", { job }),
    onOutcome: backgroundJobNotices.jobOutcome,
    log: (message, context) => void logger.warn(message, { context }),
  });
  backgroundJobs.register(
    createCredentialRefreshJob({
      accounts: services.accounts,
      notices: backgroundJobNotices,
      changed: ({ kind, accountId }) =>
        void events
          .publish("accounts.changed", { kind, accountId })
          .catch(() => undefined),
    }),
  );
  events.subscribeNotify((event) => {
    if (event.type !== "accounts.changed") return;
    void reconcileCredentialNotice(
      services.accounts,
      backgroundJobNotices,
      event.data as { kind: string; accountId: string },
    ).catch(() => undefined);
  });
  const daemonId = options.daemonId ?? createId("daemon");
  const applicationConfiguration =
    options.applicationConfiguration ??
    resolveApplicationConfiguration({
      settings: storage.settings,
      dataDir: storage.paths.home,
      env: {},
      argv: [],
    }).snapshot;
  const access =
    options.access ??
    new AccessService({
      paths: storage.paths,
      localToken: storage.localToken,
      settings: accessSettingsFromSnapshot(applicationConfiguration),
    });
  access.logger = { warn: (message) => void logger.warn(message) };
  access.notifier = {
    devicePaired: (device) =>
      events.publishBestEffort("access.device_paired", { device }),
    deviceRevoked: (deviceId, reason) =>
      events.publishBestEffort("access.device_revoked", { deviceId, reason }),
    passkeysChanged: (count) =>
      events.publishBestEffort("access.passkeys_changed", { count }),
  };
  access.onLocalTokenRotated = (token) => {
    storage.localToken = token;
  };
  const pushCore = services.conversationCore;
  access.push.start({
    subscribe: (listener) => pushCore.subscribe(listener),
    listSummaries: () =>
      pushCore.projects.list().flatMap((project) =>
        pushCore.listConversations({
          projectId: project.id,
          parentConversationId: null,
        }),
      ),
    projectName: (projectId) => pushCore.projects.get(projectId)?.name,
  });
  const tunnelRuntime = createTunnelRuntime({
    storage,
    access,
    publish: (status) =>
      events.publishBestEffort("access.tunnel_changed", { status }),
    logger: {
      warn: (message, context) =>
        void logger.warn(message, { context: { data: context } }),
    },
  });
  const infrastructure = {
    daemonId,
    host,
    port,
    storage,
    events,
    logger,
    applicationLogsEnabled: options.applicationLogsEnabled ?? false,
    storageUsage,
    maintenance,
    backgroundJobs,
    packs,
    speech,
    transcription,
    activities,
    latestRelease,
    secrets,
    auth,
    providerCatalog,
    credentialKey,
    signIn,
    subscriptionUsage,
    nerveSkills,
    agentBrowserSkills,
    browserValetSkills,
    performanceDiagnostics,
    applicationConfiguration,
    tunnel: tunnelRuntime.tunnel,
    push: access.push,
    statusResponse: () => statusResponse(runtime),
  };
  const runtime: ServerRuntime = {
    daemonId,
    startedAt: options.startedAt ?? new Date().toISOString(),
    host,
    port,
    storage,
    access,
    tunnel: tunnelRuntime.tunnel,
    setTunnelListenerFactory: tunnelRuntime.setListenerFactory,
    events,
    logger,
    applicationLogsEnabled: options.applicationLogsEnabled ?? false,
    lifecycle,
    adapterContexts: createServerAdapterContexts(services, infrastructure),
    storageUsage,
    maintenance,
    backgroundJobs,
    backgroundJobNotices,
    packs,
    speech,
    transcription,
    activities,
    latestRelease,
    secrets,
    auth,
    providerCatalog,
    credentialKey,
    signIn,
    nerveSkills,
    agentBrowserSkills,
    browserValetSkills,
    subscriptionUsage,
    performanceDiagnostics,
    resourceContainment: options.resourceContainment ?? {
      backend: "process_group",
      hardLimitsAvailable: false,
      enforcement: "best_effort",
      detail: "Managed resource containment was not initialized",
    },
    applicationConfiguration,
    dispose: () => shutdownServerRuntime(runtime),
  };
  return { runtime, lifecycle, services };
}

async function pruneConversationsAcrossProjects(
  services: RuntimeServices,
  request:
    | { strategy: "olderThanDays"; olderThanDays: number }
    | { strategy: "keepLatest"; keepLatest: number }
    | { strategy: "completed" },
  execution: MaintenanceExecution,
  projectId?: string,
): Promise<{ removedConversationCount: number; skippedCount: number }> {
  const cutoff =
    request.strategy === "olderThanDays"
      ? Date.now() - request.olderThanDays * 86_400_000
      : Infinity;
  const candidates = services.coreStorage.conversations
    .listAll()
    .filter((row) => !projectId || row.projectId === projectId)
    .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
  let removedConversationCount = 0;
  let skippedCount = 0;
  for (const [index, conversation] of candidates.entries()) {
    if (request.strategy === "keepLatest" && index < request.keepLatest)
      continue;
    if (request.strategy === "completed" && !conversation.completedAt) continue;
    if (Date.parse(conversation.updatedAt) >= cutoff) continue;
    if (conversation.status !== "idle" || conversation.pinnedAt) {
      skippedCount++;
      continue;
    }
    if (execution.cancelled()) break;
    await services.conversationCore.delete(conversation.id);
    removedConversationCount++;
  }
  return { removedConversationCount, skippedCount };
}

export function toDaemonFile(state: ServerRuntime): DaemonFile {
  return {
    daemonId: state.daemonId,
    pid: process.pid,
    host: state.host,
    port: state.port,
    url: `http://${state.host}:${state.port}`,
    mobileHttps: state.mobileHttps
      ? {
          port: state.mobileHttps.port,
          url: state.mobileHttps.url,
          caCertUrl: state.mobileHttps.caCertUrl,
        }
      : undefined,
    startedAt: state.startedAt,
    dataDir: state.storage.paths.home,
    version,
  };
}

export function statusResponse(state: ServerRuntime): StatusResponse {
  return {
    daemonId: state.daemonId,
    version,
    startedAt: state.startedAt,
    dataDir: state.storage.paths.home,
    tunnel: state.tunnel.status,
    mobileHttps: state.mobileHttps
      ? {
          port: state.mobileHttps.port,
          url: state.mobileHttps.url,
          caCertUrl: state.mobileHttps.caCertUrl,
        }
      : undefined,
    storage: {
      home: state.storage.paths.home,
      userHome: state.storage.paths.userHome,
      sqlitePath: state.storage.paths.sqlitePath,
      indexHealthy: true,
    },
    capabilities: {
      applicationLogs: state.applicationLogsEnabled,
    },
    runtime: {
      python: { available: false, source: "unavailable" },
      editors: state.adapterContexts.protocol.projects.editors.statusSnapshot(),
      terminal:
        state.adapterContexts.protocol.projects.terminal.statusSnapshot(),
    },
    resourceContainment: state.resourceContainment,
  };
}
