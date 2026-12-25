// The TypeScript side of tests/reference.rs: `node reference.mjs <reference> <command> ...`.
// Prints one JSON value on stdout. The reference checkout is only read.
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, lstatSync } from "node:fs";
import { join, relative } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { pathToFileURL } from "node:url";

const [reference, command, home, argument] = process.argv.slice(2);
const load = (path) =>
  import(pathToFileURL(join(reference, "packages", path)).href);
const server = (path) => load(`workbench-server/dist/infrastructure/${path}`);
console.log = console.error;
const print = (value) => process.stdout.write(`${JSON.stringify(value)}\n`);
const failure = (error) => ({ error: error.message });

const NOISE = [
  [/\b([a-z]+)_[0-9a-f]{32}\b/g, "$1_<id>"],
  [/_01[0-9A-HJKMNP-TV-Z]{24}/g, "_<ulid>"],
  [/\d{4}-\d\d-\d\dT\d\d[:-]\d\d[:-]\d\d([.-]\d+)?Z/g, "<time>"],
  [/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "<uuid>"],
];
const normalize = (text) =>
  NOISE.reduce((out, [from, to]) => out.replace(from, to), text);
const hash = (data) =>
  createHash("sha256").update(data).digest("hex").slice(0, 16);

/** Every file and database row below `root`, without the times and ids of the run. */
function digest(root) {
  const out = [];
  const walk = (directory) => {
    for (const name of readdirSync(directory)) {
      const path = join(directory, name);
      const key = normalize(relative(root, path));
      const stat = lstatSync(path);
      const mode = (stat.mode & 0o777).toString(8);
      if (stat.isDirectory()) {
        out.push(`${key}/ ${mode}`);
        walk(path);
      } else if (name.endsWith(".sqlite")) {
        const db = new DatabaseSync(path, { readOnly: true });
        const tables = db
          .prepare("SELECT name, sql FROM sqlite_schema ORDER BY name")
          .all();
        for (const { name: table, sql } of tables) {
          out.push(`${key} schema ${sql}`);
          if (!sql?.startsWith("CREATE TABLE")) continue;
          for (const row of db.prepare(`SELECT * FROM "${table}"`).all())
            out.push(
              `${key} ${table} ${normalize(JSON.stringify(row, (_, v) => (v instanceof Uint8Array ? Buffer.from(v).toString() : v)))}`,
            );
        }
        db.close();
      } else if (!/\.sqlite-(wal|shm)$/.test(name)) {
        const data = readFileSync(path);
        const text = /\.(jsonl?|md|txt|seen)$/.test(name);
        out.push(
          `${key} ${mode} ${hash(text ? normalize(data.toString()) : data)}`,
        );
      }
    }
  };
  walk(root);
  return out.sort();
}

switch (command) {
  // A version 1 home of the released step tests.
  case "fixture": {
    const { fixture } = await server(
      "migrations/steps/0001-conversation-core/step-fixture.js",
    );
    print(await fixture({ after: () => undefined }));
    break;
  }
  case "digest":
    print(digest(home));
    break;
  // What the released server does with a home at start.
  case "migrate": {
    const { runMigrationsInWorker } = await server(
      "migrations/framework/worker-client.js",
    );
    const { ensureLocalToken } = await server(
      "storage-bootstrap/local-token.js",
    );
    const token = await ensureLocalToken(home);
    if (!token.ok) print({ error: token.message });
    else print(await runMigrationsInWorker({ home }).catch(failure));
    break;
  }
  case "initialize": {
    const { initializeStorage } = await server(
      "storage-bootstrap/initialize.js",
    );
    const { EncryptedFileSecretProvider } = await server("secrets/index.js");
    const storage = await initializeStorage(home);
    await new EncryptedFileSecretProvider(home).set("fixture", argument);
    const { openCoreStorage } = await load(
      "conversation-core/dist/storage/core-storage.js",
    );
    openCoreStorage(join(home, "data/nerve.sqlite")).close();
    print({ token: storage.localToken });
    break;
  }
  // Reads what another server left in a home, as a start does. "write" then
  // leaves a secret and a database row of its own.
  case "read":
  case "write": {
    const { ensureLocalToken } = await server(
      "storage-bootstrap/local-token.js",
    );
    const { runMigrationsInWorker } = await server(
      "migrations/framework/worker-client.js",
    );
    const { EncryptedFileSecretProvider } = await server("secrets/index.js");
    const token = await ensureLocalToken(home);
    const plan = await runMigrationsInWorker({ home });
    const secrets = new EncryptedFileSecretProvider(home);
    await secrets.validate();
    const { openCoreStorage } = await load(
      "conversation-core/dist/storage/core-storage.js",
    );
    openCoreStorage(join(home, "data/nerve.sqlite")).close();
    const db = new DatabaseSync(join(home, "data/nerve.sqlite"));
    if (command === "write") {
      await secrets.set("fixture", argument);
      db.exec("CREATE TABLE IF NOT EXISTS probe (value TEXT)");
      db.prepare("INSERT INTO probe VALUES (?)").run(argument);
    }
    const probe = db
      .prepare("SELECT name FROM sqlite_schema WHERE name = 'probe'")
      .get()
      ? db
          .prepare("SELECT value FROM probe")
          .all()
          .map((row) => row.value)
      : [];
    db.close();
    print({
      token: token.token,
      pending: plan.pending,
      secret: (await secrets.get("fixture")) ?? null,
      probe,
      report: existsSync(join(home, "migrations/last-failure.json")),
    });
    break;
  }
  case "lock": {
    const { acquireStorageHomeLock } = await server(
      "storage-bootstrap/home-lock.js",
    );
    try {
      const lock = await acquireStorageHomeLock(home, { timeoutMs: 0 });
      print({ held: process.pid });
      // Held until stdin ends.
      process.stdin.resume();
      await new Promise((resolve) => process.stdin.on("end", resolve));
      await lock.release();
    } catch (error) {
      print(failure(error));
    }
    break;
  }
  default:
    throw new Error(`Unknown command ${command}`);
}
