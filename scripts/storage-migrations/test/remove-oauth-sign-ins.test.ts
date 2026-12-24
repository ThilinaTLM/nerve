import assert from "node:assert/strict";
import {
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  rm,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import {
  openCredential,
  sealCredential,
} from "../../../packages/workbench-server/src/domains/accounts/credential-blob.js";
import {
  EncryptedFileSecretProvider,
  loadMasterKey,
} from "../../../packages/workbench-server/src/infrastructure/secrets/index.js";
import { storagePaths } from "../../../packages/workbench-server/src/infrastructure/storage-bootstrap/paths.js";
import { removeOAuthSignIns } from "../remove-oauth-sign-ins.js";

async function withHome(run: (home: string) => Promise<void>): Promise<void> {
  const home = await mkdtemp(join(tmpdir(), "nerve-sign-outs-"));
  try {
    await run(home);
  } finally {
    await rm(home, { recursive: true, force: true });
  }
}

test("OAuth sign-ins are removed and keys and typed secrets stay", () =>
  withHome(async (home) => {
    const paths = storagePaths(home);
    const secrets = new EncryptedFileSecretProvider(home);
    await secrets.initialize();
    await secrets.set("provider:opencode-go:apiKey", "key");
    await secrets.set("provider:anthropic:oauth", "token-marker");
    await secrets.set("mcp:server", "value");
    await writeFile(
      join(paths.secretsPath, ".credentials.enc.1.2.3.0a1b2c3d.tmp"),
      "older store",
    );

    const key = await loadMasterKey(home);
    await mkdir(paths.dataPath);
    const database = new DatabaseSync(paths.sqlitePath);
    database.exec(
      "PRAGMA journal_mode=WAL; CREATE TABLE account (id TEXT PRIMARY KEY, credential BLOB, status TEXT, expires_at TEXT)",
    );
    const insert = database.prepare(
      "INSERT INTO account VALUES (?, ?, 'ready', '2027-01-01')",
    );
    const state = { refreshToken: "token-marker" };
    insert.run(
      "both",
      sealCredential(key, "both", {
        v: 1,
        secrets: { clientSecret: "typed" },
        state,
        grantedScopes: ["repo"],
        codeHash: "hash",
        identity: { login: "me" },
      }),
    );
    insert.run(
      "tokens",
      sealCredential(key, "tokens", { v: 1, secrets: {}, state }),
    );
    insert.run(
      "typed",
      sealCredential(key, "typed", { v: 1, secrets: { secret: "typed" } }),
    );
    insert.run("damaged", Buffer.from("not a credential"));
    database.close();

    const removed = await removeOAuthSignIns(home);

    assert.deepEqual(removed, {
      providers: ["anthropic"],
      accounts: ["both", "damaged", "tokens"],
    });
    assert.deepEqual(await secrets.list(), [
      "mcp:server",
      "provider:opencode-go:apiKey",
    ]);
    assert.equal(await secrets.get("provider:opencode-go:apiKey"), "key");
    assert.deepEqual((await readdir(paths.secretsPath)).sort(), [
      "credentials.enc",
      "master.key",
    ]);
    const after = new DatabaseSync(paths.sqlitePath, { readOnly: true });
    const rows = new Map(
      after
        .prepare("SELECT * FROM account")
        .all()
        .map((row) => [row.id, row]),
    );
    after.close();
    assert.deepEqual(
      openCredential(key, "both", rows.get("both")!.credential as Uint8Array),
      { v: 1, secrets: { clientSecret: "typed" }, identity: { login: "me" } },
    );
    for (const id of ["both", "tokens", "damaged"]) {
      assert.equal(rows.get(id)!.status, "needs_sign_in");
      assert.equal(rows.get(id)!.expires_at, null);
    }
    assert.equal(rows.get("tokens")!.credential, null);
    assert.equal(rows.get("damaged")!.credential, null);
    assert.equal(rows.get("typed")!.status, "ready");
    assert.equal(
      (await readFile(paths.sqlitePath)).includes("not a credential"),
      false,
    );
  }));

test("credentials without their key make the copy fail", () =>
  withHome(async (home) => {
    const secrets = new EncryptedFileSecretProvider(home);
    await secrets.initialize();
    await rm(storagePaths(home).masterKeyPath);

    await assert.rejects(removeOAuthSignIns(home), /no master key/);
    assert.equal(
      (await readdir(storagePaths(home).secretsPath)).includes("master.key"),
      false,
    );
  }));
