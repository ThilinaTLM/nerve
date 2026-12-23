// `pnpm gpui:dev [--slot N] [app args]`: builds what the GPUI client and its
// daemon need, prepares the slot's home, then runs the client. The client
// uses the slot's running daemon or starts its own (stopped when it exits),
// like `pnpm desktop:dev`. Other arguments go to nerve-gpui (`--theme`, `--size`).
// `--release` runs the release build instead of the debug one.
// `--perf` runs the performance build instead and writes a new trace per
// launch (see .nerve/skills/gpui-qa/performance.md).
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { CliError, defineCli } from "../../../scripts/cli/main.ts";
import {
  assertSlotPaths,
  createSlotParent,
  developmentEnvironment,
  resolveStorageSlot,
} from "../../../scripts/development/storage-slot.ts";
import { preflightSlot } from "../../../scripts/development/slot-preflight.ts";
import { runCommand } from "../../../scripts/development/owned-processes.ts";

function splitArgs(args: string[]): {
  slotArgs: string[];
  appArgs: string[];
  perf: boolean;
  release: boolean;
} {
  const all = args.filter((arg) => arg !== "--");
  const perf = all.includes("--perf");
  const release = all.includes("--release");
  if (perf && release) {
    throw new Error(
      "Use either --release or --perf; --perf already has release speed.",
    );
  }
  const rest = all.filter((arg) => arg !== "--perf" && arg !== "--release");
  const index = rest.indexOf("--slot");
  if (index < 0) return { slotArgs: [], appArgs: rest, perf, release };
  return {
    slotArgs: rest.slice(index, index + 2),
    appArgs: [...rest.slice(0, index), ...rest.slice(index + 2)],
    perf,
    release,
  };
}

/** A new trace file per launch, where the gpui-qa driver keeps its traces.
 * An inherited `NERVE_GPUI_PERF` is ignored: launches started from a Nerve
 * daemon can inherit another client's file, and two writers mix their runs. */
async function perfTrace(gpui: string, slot: number): Promise<string> {
  const dir = join(gpui, "target", "ui-driver", "perf");
  await mkdir(dir, { recursive: true });
  const stamp = new Date().toISOString().slice(0, 19).replace(/[-:]/g, "");
  return join(dir, `slot-${slot}-${stamp}.jsonl`);
}

async function main(args: string[]): Promise<void> {
  const { slotArgs, appArgs, perf, release } = splitArgs(args);
  const slot = resolveStorageSlot(slotArgs);
  // The slot's home and ports reach the daemon the client starts.
  const env = developmentEnvironment(slot);
  const options = { cwd: slot.repo, env };
  const gpui = join(slot.repo, "packages", "desktop-gpui");
  await createSlotParent(slot);
  await runCommand("pnpm", ["-w", "build:native"], options);
  await runCommand(
    "pnpm",
    [
      "--filter",
      "@nervekit/workbench-server...",
      // The configure-nerve skill runs this checkout's SDK on dev slots.
      "--filter",
      "@nervekit/extension-sdk...",
      "build",
    ],
    options,
  );
  // The perf build has release speed, symbols for `perf` and the trace; it
  // lives in target/profiling, so switching never rebuilds the debug one.
  const build = perf
    ? [
        "build",
        "--profile",
        "profiling",
        "-p",
        "nerve-desktop",
        "--features",
        "perf",
      ]
    : ["build", ...(release ? ["--release"] : []), "-p", "nerve-desktop"];
  const targetDir = perf ? "profiling" : release ? "release" : "debug";
  await runCommand("cargo", build, { ...options, cwd: gpui });
  const reused = await preflightSlot(slot);
  if (reused) {
    console.log(
      "[nerve] Reusing the authenticated development daemon (not owned by this launch).",
    );
  } else {
    await runCommand(
      "pnpm",
      [
        "exec",
        "tsx",
        "scripts/development/prepare-slot.ts",
        "--slot",
        String(slot.slot),
      ],
      options,
    );
  }
  await assertSlotPaths(slot);
  console.log(`[nerve] development home: ${slot.home}`);
  console.log(`[nerve] HTTP ${slot.httpPort}, mobile HTTPS ${slot.httpsPort}`);
  let appEnv = env;
  let summary = "";
  if (perf) {
    const trace = await perfTrace(gpui, slot.slot);
    appEnv = { ...env, NERVE_GPUI_PERF: trace };
    summary = `python3 .nerve/skills/gpui-qa/scripts/uidriver.py perf report --file ${trace} --timeline 5`;
    console.log(`[nerve] performance trace: ${trace}`);
    console.log(`[nerve] summarize: ${summary}`);
  }
  // Run the binary itself, not `cargo run`, so stop signals reach the client.
  await runCommand(
    join(gpui, "target", targetDir, "nerve-gpui"),
    ["--home", slot.home, ...appArgs],
    { ...options, env: appEnv, cwd: gpui },
  );
  if (summary) console.log(`[nerve] summarize the trace: ${summary}`);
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
