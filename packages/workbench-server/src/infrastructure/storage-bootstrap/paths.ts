import { homedir } from "node:os";
import { join } from "node:path";
import { userConfigurationRoot } from "../configuration/scope-paths.js";

export interface StoragePaths {
  home: string;
  /** The operating system user's home directory (not the Nerve home). */
  userHome: string;
  manifestPath: string;
  daemonPath: string;
  configPath: string;
  daemonConfigPath: string;
  uiConfigPath: string;
  permissionsConfigPath: string;
  providersConfigPath: string;
  /** Legacy `config/accounts.json`; read only by the migration steps that move it into the account table. */
  accountsConfigPath: string;
  secretsPath: string;
  masterKeyPath: string;
  credentialsPath: string;
  localTokenPath: string;
  /** Per-device credential hashes and owner passkeys (0600). */
  devicesPath: string;
  /** Web Push VAPID key pair (0600). */
  vapidKeysPath: string;
  dataPath: string;
  sqlitePath: string;
  conversationsPath: string;
  imagesPath: string;
  plansPath: string;
  /** Durable values of extensions per project, `data/extension-store/<extension>/<project>/<key>.json`. */
  extensionStorePath: string;
  agentPath: string;
  suggestionsPath: string;
  /** User agent profiles, `agent/agent-profiles/`. */
  agentProfilesPath: string;
  /** The released location `data/agent-profiles/`; only migration steps up to 0005 read it. */
  agentProfilesConfigPath: string;
  /** Downloaded, versioned content (models, runtimes): `packs/<id>/<version>/`. Nerve-owned, not cache. */
  packsPath: string;
  /** Stage 1 of the local language model proposal (temporary): saved dictation clips. Outside `data/`, so not backed up. */
  dictateClipsPath: string;
  tlsPath: string;
  tmpPath: string;
  cachePath: string;
  queryCachePath: string;
  logsPath: string;
  /** JSONL audit trail of authentication events (never secrets). */
  accessAuditPath: string;
  crashesPath: string;
  migrationsPath: string;
  migrationWorkPath: string;
  migrationFailureReportPath: string;
  migrationReportsPath: string;
  backupsPath: string;
  storageBackupsPath: string;
  quarantineFilesPath: string;
}

export function resolveDataDir(explicitHome = process.env.NERVE_HOME): string {
  return explicitHome && explicitHome.trim().length > 0
    ? explicitHome
    : join(homedir(), ".nerve");
}

export function storagePaths(home = resolveDataDir()): StoragePaths {
  const configPath = userConfigurationRoot(home);
  const secretsPath = join(home, "secrets");
  const dataPath = join(home, "data");
  const agentPath = join(home, "agent");
  const migrationsPath = join(home, "migrations");
  const cachePath = join(home, "cache");
  return {
    home,
    userHome: homedir(),
    manifestPath: join(home, "manifest.json"),
    daemonPath: join(home, "daemon.json"),
    configPath,
    daemonConfigPath: join(configPath, "daemon.json"),
    uiConfigPath: join(configPath, "ui.json"),
    permissionsConfigPath: join(configPath, "permissions.json"),
    providersConfigPath: join(configPath, "providers.json"),
    accountsConfigPath: join(configPath, "accounts.json"),
    secretsPath,
    masterKeyPath: join(secretsPath, "master.key"),
    credentialsPath: join(secretsPath, "credentials.enc"),
    localTokenPath: join(secretsPath, "daemon-token"),
    devicesPath: join(secretsPath, "devices.json"),
    vapidKeysPath: join(secretsPath, "vapid-keys.json"),
    dataPath,
    sqlitePath: join(dataPath, "nerve.sqlite"),
    conversationsPath: join(dataPath, "conversations"),
    imagesPath: join(dataPath, "images"),
    plansPath: join(dataPath, "plans"),
    extensionStorePath: join(dataPath, "extension-store"),
    agentPath,
    suggestionsPath: join(agentPath, "suggestions"),
    agentProfilesPath: join(agentPath, "agent-profiles"),
    agentProfilesConfigPath: join(dataPath, "agent-profiles"),
    packsPath: join(home, "packs"),
    dictateClipsPath: join(home, "dictate-clips"),
    tlsPath: join(home, "tls"),
    tmpPath: join(home, "tmp"),
    cachePath,
    queryCachePath: join(cachePath, "query-cache.sqlite"),
    logsPath: join(home, "logs"),
    accessAuditPath: join(home, "logs", "access-audit.jsonl"),
    crashesPath: join(home, "crashes"),
    migrationsPath,
    migrationWorkPath: join(migrationsPath, "work"),
    migrationFailureReportPath: join(migrationsPath, "last-failure.json"),
    migrationReportsPath: join(migrationsPath, "reports"),
    backupsPath: join(home, "backups"),
    storageBackupsPath: join(home, "backups", "storage"),
    quarantineFilesPath: join(dataPath, "quarantine", "files"),
  };
}
