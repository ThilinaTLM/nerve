// The migrator: the released home migrations, frozen into one bundle. The Rust server runs
// it as a child process, `node main.js`, while it holds `<home>.startup.lock`.
//
// stdin:  one request line {op: "migrate"|"discard"|"rollback"|"metadata", home, ids?,
//         freshHomeClass?, dryRun?}, then stays open. Its end means the parent is gone.
// stdout: JSON lines {type: "progress"|"log"|"done"|"error", ...}.
// stderr: everything else, including every `console` call.
//
// `reference:` imports come from the reference build (see build.mjs).
import { createInterface } from "node:readline";
import { format } from "node:util";
import {
  isMainThread,
  parentPort,
  Worker,
  workerData,
} from "node:worker_threads";
import { runMigrations } from "reference:infrastructure/migrations/framework/runner.js";
import {
  discardFailedItems,
  rollbackFailedMigration,
} from "reference:infrastructure/migrations/framework/recovery.js";
import { MIGRATION_METADATA } from "reference:infrastructure/migrations/framework/registry-metadata.js";
import { storageLockPath } from "reference:infrastructure/storage-bootstrap/home-lock.js";

type Request = {
  op: "migrate" | "discard" | "rollback" | "metadata";
  home: string;
  ids?: string[];
  freshHomeClass?: "standard" | "disposable";
  dryRun?: boolean;
};

if (isMainThread) supervise();
else await work(workerData as Request);

/** The main thread only supervises: a worker blocked in SQLite cannot delay the exit. */
function supervise(): void {
  let settled = false;
  const finish = (message: object) => {
    if (settled) return;
    settled = true;
    // Exit once the line is written; stdin would keep the process alive.
    process.stdout.write(`${JSON.stringify(message)}\n`, () => process.exit(0));
  };
  const start = (request: Request) => {
    const worker = new Worker(new URL(import.meta.url), {
      workerData: request,
    });
    worker.on("message", (message: { type: string }) => {
      if (message.type === "done" || message.type === "error") finish(message);
      else process.stdout.write(`${JSON.stringify(message)}\n`);
    });
    worker.on("error", (error) =>
      finish({ type: "error", message: error.message, stack: error.stack }),
    );
    worker.on("exit", (code) =>
      finish({
        type: "error",
        message: `Migration worker exited unexpectedly (code ${code}).`,
      }),
    );
  };

  // The parent died, even by SIGKILL: stop at once, or a new daemon that reclaims its
  // lock would migrate beside us. The journals survive this like a crash.
  const orphaned = () => process.kill(process.pid, "SIGKILL");
  let started = false;
  const lines = createInterface({ input: process.stdin });
  lines.on("line", (line) => {
    if (started) return;
    started = true;
    try {
      start(JSON.parse(line) as Request);
    } catch (error) {
      finish({ type: "error", message: String(error) });
    }
  });
  lines.on("close", orphaned);
  process.stdin.on("error", orphaned);
}

async function work(request: Request): Promise<void> {
  // stdout belongs to the protocol.
  const toStderr = (...args: unknown[]) =>
    void process.stderr.write(`${format(...args)}\n`);
  for (const method of [
    "log",
    "info",
    "warn",
    "error",
    "debug",
    "trace",
  ] as const)
    console[method] = toStderr;
  const post = (message: object) => parentPort!.postMessage(message);
  try {
    post({ type: "done", result: await execute(request, post) });
  } catch (error) {
    post({
      type: "error",
      message: error instanceof Error ? error.message : String(error),
      stack: error instanceof Error ? error.stack : undefined,
    });
  }
}

async function execute(
  request: Request,
  post: (message: object) => void,
): Promise<unknown> {
  if (request.op === "metadata") return MIGRATION_METADATA;
  // The parent holds the lock; this is a non-owning stand-in with the same path.
  const lock = {
    path: storageLockPath(request.home),
    release: async () => undefined,
  };
  switch (request.op) {
    case "migrate":
      return runMigrations(request.home, {
        lock,
        freshHomeClass: request.freshHomeClass,
        dryRun: request.dryRun,
        onLog: (line: string) => post({ type: "log", line }),
        onProgress: (progress: object) => post({ type: "progress", progress }),
      });
    case "discard":
      await discardFailedItems(request.home, request.ids ?? [], { lock });
      return null;
    case "rollback":
      await rollbackFailedMigration(request.home, { lock });
      return null;
    default:
      throw new Error(`Unknown migrator operation: ${String(request.op)}`);
  }
}
