import assert from "node:assert/strict";
import { mkdir, mkdtemp, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { removeTree } from "@nervekit/test-kit";
import { acquireStorageHomeLock } from "../../../src/infrastructure/storage-bootstrap/home-lock.js";
import { initializeStorage } from "../../../src/infrastructure/storage-bootstrap/initialize.js";
import { ensureLocalToken } from "../../../src/infrastructure/storage-bootstrap/local-token.js";
import { storagePaths } from "../../../src/infrastructure/storage-bootstrap/paths.js";
import { isFreshNerveHome } from "../../../src/infrastructure/storage-bootstrap/state-layout.js";

async function withHome(run: (home: string) => Promise<void>): Promise<void> {
  const parent = await mkdtemp(join(tmpdir(), "nerve-first-start-"));
  try {
    await run(join(parent, "home"));
  } finally {
    await removeTree(parent);
  }
}

test("a first start that stopped after the manifest is finished", () =>
  withHome(async (home) => {
    await initializeStorage(home);
    const paths = storagePaths(home);
    await rm(paths.credentialsPath);
    await rm(paths.daemonConfigPath);

    const storage = await initializeStorage(home);

    assert.ok((await readdir(paths.secretsPath)).includes("credentials.enc"));
    assert.ok((await readdir(paths.configPath)).includes("daemon.json"));
    assert.equal(storage.localToken.startsWith("nt_"), true);
  }));

test("missing credentials beside a database stay an error", () =>
  withHome(async (home) => {
    await initializeStorage(home);
    const paths = storagePaths(home);
    await rm(paths.credentialsPath);
    await writeFile(paths.sqlitePath, "");

    await assert.rejects(
      initializeStorage(home),
      /credential storage is incomplete/,
    );
  }));

test("temp files of a crashed first start leave the home fresh", () =>
  withHome(async (home) => {
    await mkdir(join(home, "secrets"), { recursive: true });
    for (const name of [
      ".daemon.json.1.2.3.0a1b2c3d.tmp",
      ".manifest.json.1.2.3.0a1b2c3d.tmp",
      "secrets/.daemon-token.1.2.3.0a1b2c3d.tmp",
      "secrets/.devices.json.1.2.3.0a1b2c3d.tmp",
    ])
      await writeFile(join(home, name), "partial");
    assert.equal(await isFreshNerveHome(home), true);

    await writeFile(join(home, ".other.1.2.3.0a1b2c3d.tmp"), "");
    assert.equal(await isFreshNerveHome(home), false);
  }));

test("an empty token from a crashed first start is replaced", () =>
  withHome(async (home) => {
    await mkdir(join(home, "secrets"), { recursive: true });
    await writeFile(storagePaths(home).localTokenPath, "");

    const result = await ensureLocalToken(home);

    assert.equal(result.ok && result.token.startsWith("nt_"), true);
    assert.deepEqual(await readdir(join(home, "secrets")), ["daemon-token"]);
  }));

test("a trailing separator keeps the lock beside the home", () =>
  withHome(async (home) => {
    const lock = await acquireStorageHomeLock(`${home}//`);
    try {
      assert.equal(lock.path, `${home}.startup.lock`);
      assert.equal(await isFreshNerveHome(home), true);
    } finally {
      await lock.release();
    }
  }));
