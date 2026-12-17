// `pnpm gpui:dev [--slot N] [app args]`: builds what the GPUI client and its
// daemon need, prepares the slot's home, then runs the client. The client
// uses the slot's running daemon or starts its own (stopped when it exits),
// like `pnpm desktop:dev`. Other arguments go to nerve-gpui (`--theme`, `--size`).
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

function splitArgs(args: string[]): { slotArgs: string[]; appArgs: string[] } {
  const rest = args.filter((arg) => arg !== "--");
  const index = rest.indexOf("--slot");
  if (index < 0) return { slotArgs: [], appArgs: rest };
  return {
    slotArgs: rest.slice(index, index + 2),
    appArgs: [...rest.slice(0, index), ...rest.slice(index + 2)],
  };
}

async function main(args: string[]): Promise<void> {
  const { slotArgs, appArgs } = splitArgs(args);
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
  await runCommand("cargo", ["build", "-p", "nerve-app"], {
    ...options,
    cwd: gpui,
  });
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
  // Run the binary itself, not `cargo run`, so stop signals reach the client.
  await runCommand(
    join(gpui, "target", "debug", "nerve-gpui"),
    ["--home", slot.home, ...appArgs],
    { ...options, cwd: gpui },
  );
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
