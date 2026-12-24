// `pnpm gpui:lab [mock] [lab args]`: shows a UI mock from
// `crates/nerve-lab/mocks/<mock>.rs` in a window, without a daemon. Saving the
// mock, the lab or `nerve-ui` rebuilds and reopens it on the same selection.
// Without a name it shows the tracked sample. Other arguments (`--option`,
// `--state`, `--theme`, `--size`, `--alone`) go to the lab's first window.
import { spawn, type ChildProcess } from "node:child_process";
import { existsSync, statSync, watch } from "node:fs";
import { mkdir, readdir } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createDebouncedTask } from "../../primitives/src/debounced-task.ts";
import { SerialQueue } from "../../primitives/src/serial-queue.ts";
import { CliError, defineCli } from "../../../scripts/cli/main.ts";
import { runCommand } from "../../../scripts/development/owned-processes.ts";

/** The repository root: the Cargo workspace and its `target/`. */
const REPO = fileURLToPath(new URL("../../..", import.meta.url));
const LAB = join(REPO, "crates", "nerve-lab");
const BINARY = join(
  REPO,
  "target",
  "debug",
  process.platform === "win32" ? "nerve-lab.exe" : "nerve-lab",
);
/** Editors write a file in several steps. */
const SAVE_SETTLE_MS = 150;

async function requireMock(name: string): Promise<void> {
  if (existsSync(join(LAB, "mocks", `${name}.rs`))) return;
  const files = await readdir(join(LAB, "mocks"));
  const names = files
    .filter((file) => file.endsWith(".rs"))
    .map((file) => file.slice(0, -3));
  throw new Error(`No mock "${name}". Available: ${names.join(", ")}.`);
}

async function main(args: string[]): Promise<void> {
  const rest = args.filter((arg) => arg !== "--");
  const name = rest[0] && !rest[0].startsWith("-") ? rest.shift()! : "sample";
  await requireMock(name);
  const selections = join(REPO, "target", "lab");
  await mkdir(selections, { recursive: true });
  const selection = ["--selection", join(selections, `${name}.json`)];

  const build = () =>
    runCommand("cargo", ["build", "-p", "nerve-lab"], {
      cwd: REPO,
      env: { ...process.env, NERVE_LAB_MOCK: name },
    });

  await new Promise<void>((resolve, reject) => {
    const queue = new SerialQueue();
    let lab: ChildProcess | undefined;
    let shown = 0;
    let labArgs = rest;

    const finish = (error?: Error) => {
      for (const watcher of watchers) watcher.close();
      rebuild.cancel();
      const last = lab;
      lab = undefined;
      last?.kill();
      if (error) reject(error);
      else resolve();
    };
    const open = () => {
      const previous = lab;
      const child = spawn(BINARY, [...selection, ...labArgs], {
        stdio: "inherit",
      });
      // Later windows restore the selection file instead.
      labArgs = [];
      lab = child;
      previous?.kill();
      child.once("error", finish);
      child.once("exit", (code) => {
        if (lab !== child) return;
        lab = undefined;
        if (code === 0) finish();
        else if (shown === 0) finish(new Error("The lab did not start."));
        else
          console.log("[nerve] The lab stopped; save a change to reopen it.");
      });
    };
    const cycle = async () => {
      try {
        await build();
      } catch {
        // Cargo printed why. The window with the last good build stays.
        console.log("[nerve] Build failed; save a change to try again.");
        return;
      }
      const built = statSync(BINARY).mtimeMs;
      if (built === shown && lab) return;
      open();
      shown = built;
    };
    const rebuild = createDebouncedTask(
      () => queue.run(cycle).catch(finish),
      SAVE_SETTLE_MS,
    );
    const watchers = [
      join(LAB, "mocks"),
      join(LAB, "src"),
      join(REPO, "crates", "nerve-ui", "src"),
    ].map((dir) => watch(dir, { recursive: true }, () => rebuild.schedule()));
    process.once("SIGINT", () => finish());
    process.once("SIGTERM", () => finish());
    void queue.run(cycle).catch(finish);
  });
}

await defineCli(import.meta.url, async (args) => {
  try {
    await main(args);
  } catch (error) {
    throw new CliError(`[nerve] ${(error as Error).message}`, {
      cause: error,
    });
  }
});
