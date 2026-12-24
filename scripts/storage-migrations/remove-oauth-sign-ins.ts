import { lstat, readdir, rm } from "node:fs/promises";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import {
  openCredential,
  sealCredential,
} from "../../packages/workbench-server/src/domains/accounts/credential-blob.js";
import {
  EncryptedFileSecretProvider,
  loadMasterKey,
} from "../../packages/workbench-server/src/infrastructure/secrets/index.js";
import { storagePaths } from "../../packages/workbench-server/src/infrastructure/storage-bootstrap/paths.js";

/** Files a copy keeps in `secrets/`. A crash's temp file can hold an older store. */
const SECRET_FILES = new Set([
  "master.key",
  "credentials.enc",
  "daemon-token",
  "devices.json",
  "vapid-keys.json",
]);

export type RemovedSignIns = {
  /** Providers whose OAuth sign-in was removed. */
  providers: string[];
  /** Accounts that now need a new sign-in. */
  accounts: string[];
};

/**
 * Remove OAuth sign-ins (providers and accounts) from a copied home, never from
 * the original: refreshing a copied token can invalidate the original. API
 * keys, typed-in account secrets and other secrets stay. Any error means the
 * copy is not safe to use.
 */
export async function removeOAuthSignIns(
  home: string,
): Promise<RemovedSignIns> {
  const paths = storagePaths(home);
  const removed: RemovedSignIns = { providers: [], accounts: [] };
  let key: Buffer | undefined;
  const masterKey = async () => {
    // loadMasterKey creates a missing key, which must not happen here.
    if (!(await exists(paths.masterKeyPath)))
      throw new Error("The copied home has credentials but no master key.");
    return (key ??= await loadMasterKey(home));
  };

  for (const name of await readdir(paths.secretsPath).catch(missing([])))
    if (!SECRET_FILES.has(name))
      await rm(join(paths.secretsPath, name), { recursive: true, force: true });

  if (await exists(paths.credentialsPath)) {
    await masterKey();
    const secrets = new EncryptedFileSecretProvider(home);
    for (const name of await secrets.list()) {
      const provider = /^provider:(.+):oauth$/.exec(name)?.[1];
      if (!provider) continue;
      await secrets.delete(name);
      removed.providers.push(provider);
    }
  }

  if (!(await exists(paths.sqlitePath))) return removed;
  const database = new DatabaseSync(paths.sqlitePath);
  try {
    const hasAccounts = database
      .prepare(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'account'",
      )
      .get();
    const rows = hasAccounts
      ? database
          .prepare(
            "SELECT id, credential FROM account WHERE credential IS NOT NULL ORDER BY id",
          )
          .all()
      : [];
    for (const row of rows) {
      const id = row.id as string;
      const accountKey = await masterKey();
      let credential: Uint8Array | null = null;
      try {
        const blob = openCredential(accountKey, id, row.credential as Buffer);
        // A blob without provider state holds only what the user typed in.
        if (blob.state === undefined) continue;
        const { state, grantedScopes, codeHash, error, ...kept } = blob;
        if (Object.keys(kept.secrets).length > 0)
          credential = sealCredential(accountKey, id, kept);
      } catch {
        // A blob that cannot be opened may hold a sign-in.
      }
      database
        .prepare(
          "UPDATE account SET credential = ?, status = 'needs_sign_in', expires_at = NULL WHERE id = ?",
        )
        .run(credential, id);
      removed.accounts.push(id);
    }
    // Old tokens stay in free pages and the WAL until both are rewritten.
    database.exec("VACUUM");
    const checkpoint = database
      .prepare("PRAGMA wal_checkpoint(TRUNCATE)")
      .get();
    if (checkpoint?.busy !== 0)
      throw new Error("Could not rewrite the copied database.");
  } finally {
    database.close();
  }
  return removed;
}

async function exists(path: string): Promise<boolean> {
  return (await lstat(path).catch(missing(null))) !== null;
}

function missing<T>(fallback: T) {
  return (error: NodeJS.ErrnoException): T => {
    if (error.code !== "ENOENT") throw error;
    return fallback;
  };
}
