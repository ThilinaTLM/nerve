import { HomeAdmissionError } from "@nervekit/contracts/settings";
import { chmod, mkdir } from "node:fs/promises";
import {
  defaultSettings,
  type Settings,
  type NerveHomeClass,
  settingsSchema,
  updateSettingsRequestSchema,
  type UpdateSettingsRequest,
  type UserConfiguration,
} from "@nervekit/contracts/settings";
import { pathExists } from "./json.js";
import { ensureLocalToken } from "./local-token.js";
import { runMigrationsInWorker } from "../migrations/framework/worker-client.js";
import type { MigrationProgress } from "../migrations/framework/step.js";
import { resolveDataDir, type StoragePaths, storagePaths } from "./paths.js";
import {
  configurationWithSettings,
  initializeHomeConfiguration,
  readHomeConfiguration,
  revalidateHomeConfigurationAfterMigration,
  settingsFromConfiguration,
  writeHomeConfiguration,
} from "../configuration/home-configuration.js";
import type { HomeConfigurationDocumentId } from "../configuration/home-configuration-codecs.js";
import { inspectNerveHome } from "./state-layout.js";
import { storageLockPath } from "./home-lock.js";
import {
  acquireStorageStartupLock,
  type StorageStartupLock,
} from "./startup-lock.js";
import { EncryptedFileSecretProvider } from "../secrets/index.js";
import { serializeSettingsMutation } from "./settings-mutations.js";

function settingsDocumentsTouched(
  patch: UpdateSettingsRequest,
): HomeConfigurationDocumentId[] {
  const ids = new Set<HomeConfigurationDocumentId>();
  for (const key of Object.keys(patch)) {
    if (["application", "logging"].includes(key)) ids.add("daemon");
    else if (
      [
        "ui",
        "desktop",
        "notifications",
        "transcription",
        "speech",
        "conversationTitles",
      ].includes(key)
    )
      ids.add("ui");
    else if (key === "permissions") ids.add("permissions");
  }
  return [...ids];
}

const HOME_DIRECTORIES: Array<[keyof StoragePaths, number]> = [
  ["configPath", 0o755],
  ["secretsPath", 0o700],
  ["dataPath", 0o700],
  ["conversationsPath", 0o700],
  ["imagesPath", 0o700],
  ["plansPath", 0o755],
  ["tlsPath", 0o700],
  ["tmpPath", 0o700],
  ["cachePath", 0o700],
  ["logsPath", 0o700],
  ["crashesPath", 0o700],
  ["migrationsPath", 0o700],
  ["backupsPath", 0o700],
];

export interface StorageInitializationTimings {
  homeInspectionMs: number;
  sqliteMigrationCheckMs: number;
  sqliteMigrationApplyMs: number;
  canonicalOpenMs: number;
}

export interface InitializedStorage {
  paths: StoragePaths;
  configuration: UserConfiguration;
  /** Runtime projection used by the existing application feature APIs. */
  settings: Settings;
  localToken: string;
  timings: StorageInitializationTimings;
}

export async function readCurrentSettingsForBootstrap(
  home = resolveDataDir(),
): Promise<Settings> {
  const inspection = await inspectNerveHome(home);
  if (inspection.kind === "current") {
    return settingsFromConfiguration(
      await readHomeConfiguration(storagePaths(home)),
    );
  }
  if (inspection.kind === "unsupported")
    throw new HomeAdmissionError(inspection.failureKind, inspection.reason);
  return defaultSettings;
}

export async function initializeStorage(
  home = resolveDataDir(),
  options: {
    /** Receives every migration progress report while storage upgrades. */
    onMigrationProgress?: (progress: MigrationProgress) => void;
    /** Token already resolved by the caller (see `ensureLocalToken`). */
    localToken?: string;
    /** Applies only to a fresh home; existing homes retain their class. */
    freshHomeClass?: NerveHomeClass;
    /** Caller retains ownership through daemon publication and releases it. */
    startupLock?: StorageStartupLock;
  } = {},
): Promise<InitializedStorage> {
  const paths = storagePaths(home);
  if (
    options.startupLock &&
    options.startupLock.path !== storageLockPath(home)
  ) {
    throw new Error("Storage startup lock does not belong to this home.");
  }
  const startupLock =
    options.startupLock ?? (await acquireStorageStartupLock(home));
  try {
    let localToken = options.localToken;
    if (!localToken) {
      const resolved = await ensureLocalToken(home);
      if (!resolved.ok) throw new Error(resolved.message);
      localToken = resolved.token;
    }

    const homeInspectionStartedAt = performance.now();
    const migrationResult = await runMigrationsInWorker({
      home,
      freshHomeClass: options.freshHomeClass,
      onProgress: options.onMigrationProgress,
    });
    const homeInspectionMs = Math.round(
      performance.now() - homeInspectionStartedAt,
    );
    const fresh = migrationResult.fresh;
    await mkdir(paths.home, { recursive: true, mode: 0o700 });
    await chmod(paths.home, 0o700).catch(() => undefined);
    for (const [key, mode] of HOME_DIRECTORIES) {
      const directory = paths[key];
      await mkdir(directory, { recursive: true, mode });
      await chmod(directory, mode).catch(() => undefined);
    }

    // The bind-settings read ran before migration and may have cached legacy
    // schema failures. Only an actual successful conversion grants automatic
    // revalidation; up-to-date startup must not accept manual repairs silently.
    if (migrationResult.pending.length > 0)
      await revalidateHomeConfigurationAfterMigration(paths);

    // The manifest of a fresh home is written before settings and secrets. A
    // home with neither credentials nor a database never finished its first
    // start, so finish it instead of reporting damaged credential storage.
    const unfinished =
      fresh ||
      (!(await pathExists(paths.credentialsPath)) &&
        !(await pathExists(paths.sqlitePath)));
    if (unfinished) {
      await initializeHomeConfiguration(paths);
      // The bind-settings read may have cached the missing documents.
      await revalidateHomeConfigurationAfterMigration(paths);
    }
    const configuration = await readHomeConfiguration(paths);
    const secretProvider = new EncryptedFileSecretProvider(paths.home);
    if (unfinished) {
      await secretProvider.initialize();
    } else {
      await secretProvider.validate();
    }
    const sqliteMigrationApplyMs = 0;
    const sqliteMigrationCheckMs = 0;
    const canonicalOpenMs = 0;
    const settings = settingsFromConfiguration(configuration);

    return {
      paths,
      configuration,
      settings,
      localToken,
      timings: {
        homeInspectionMs,
        sqliteMigrationCheckMs,
        sqliteMigrationApplyMs,
        canonicalOpenMs,
      },
    };
  } finally {
    if (!options.startupLock) await startupLock.release();
  }
}

export function writeSettings(
  storage: InitializedStorage,
  patch: UpdateSettingsRequest | ((current: Settings) => UpdateSettingsRequest),
): Promise<Settings> {
  return serializeSettingsMutation(storage, () =>
    applySettingsPatch(
      storage,
      updateSettingsRequestSchema.parse(
        typeof patch === "function" ? patch(storage.settings) : patch,
      ),
    ),
  );
}

/**
 * Records the loopback port the private tunnel listens on. Daemon-internal:
 * the settings patch schema does not accept it from clients.
 */
export function writeTunnelListenerPort(
  storage: InitializedStorage,
  listenerPort: number,
): Promise<Settings> {
  return serializeSettingsMutation(storage, () =>
    applySettingsPatch(
      storage,
      { application: {} },
      { tunnelListenerPort: listenerPort },
    ),
  );
}

async function applySettingsPatch(
  storage: InitializedStorage,
  patch: UpdateSettingsRequest,
  internal: { tunnelListenerPort?: number } = {},
): Promise<Settings> {
  const next = settingsSchema.parse({
    ...storage.settings,
    ...patch,
    application: {
      ...storage.settings.application,
      ...(patch.application ?? {}),
      network: {
        ...storage.settings.application.network,
        ...(patch.application?.network ?? {}),
        tunnel:
          patch.application?.network?.tunnel ||
          storage.settings.application.network.tunnel ||
          internal.tunnelListenerPort !== undefined
            ? {
                ...storage.settings.application.network.tunnel,
                ...patch.application?.network?.tunnel,
                ...(internal.tunnelListenerPort !== undefined
                  ? { listenerPort: internal.tunnelListenerPort }
                  : {}),
              }
            : undefined,
        // An empty string clears the saved public URL.
        publicUrl:
          (patch.application?.network?.publicUrl ??
            storage.settings.application.network.publicUrl) ||
          undefined,
      },
      diagnostics: {
        ...storage.settings.application.diagnostics,
        ...(patch.application?.diagnostics ?? {}),
      },
      daemon: {
        ...storage.settings.application.daemon,
        ...(patch.application?.daemon ?? {}),
      },
      electron: {
        ...storage.settings.application.electron,
        ...(patch.application?.electron ?? {}),
      },
    },
    ui: { ...storage.settings.ui, ...(patch.ui ?? {}) },
    desktop: { ...storage.settings.desktop, ...(patch.desktop ?? {}) },
    notifications: {
      ...storage.settings.notifications,
      ...(patch.notifications ?? {}),
      ...(patch.notifications?.events
        ? {
            events: {
              ...storage.settings.notifications.events,
              ...patch.notifications.events,
            },
          }
        : {}),
    },
    transcription: {
      ...storage.settings.transcription,
      ...(patch.transcription ?? {}),
    },
    speech: { ...storage.settings.speech, ...(patch.speech ?? {}) },
    logging: { ...storage.settings.logging, ...(patch.logging ?? {}) },
  });
  storage.configuration = await writeHomeConfiguration(
    storage.paths,
    configurationWithSettings(storage.configuration, next),
    settingsDocumentsTouched(patch),
  );
  storage.settings = settingsFromConfiguration(storage.configuration);
  return storage.settings;
}
