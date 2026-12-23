// `pnpm gpui:web [--slot N] [--release]`: builds the GPUI client for the
// browser and serves it for a dev slot. Uses the slot's running daemon or
// starts its own, stopped with this command. Sign in with the link it prints.
import { createRequire } from "node:module";
import { join } from "node:path";
import { CliError, defineCli } from "../../../scripts/cli/main.ts";
import {
  assertSlotPaths,
  createSlotParent,
  developmentEnvironment,
  resolveStorageSlot,
} from "../../../scripts/development/storage-slot.ts";
import {
  assertPortFree,
  preflightSlot,
} from "../../../scripts/development/slot-preflight.ts";
import {
  type OwnedCommand,
  runCommand,
  runOwned,
} from "../../../scripts/development/owned-processes.ts";
import { buildWeb } from "./build-web.ts";

async function main(args: string[]): Promise<void> {
  const release = args.includes("--release");
  const slot = resolveStorageSlot(
    args.filter((arg) => arg !== "--" && arg !== "--release"),
  );
  const env = developmentEnvironment(slot);
  const options = { cwd: slot.repo, env };
  const gpui = join(slot.repo, "packages", "nerve-gpui");
  const port = slot.uiPort + 100;
  await createSlotParent(slot);
  await assertPortFree(port);

  const dist = await buildWeb(release ? "release" : "web-dev", env);
  await runCommand("cargo", ["build", "-p", "nerve-web-serve"], {
    ...options,
    cwd: gpui,
  });

  const commands: OwnedCommand[] = [
    [
      join(gpui, "target", "debug", "nerve-web-serve"),
      ["--home", slot.home, "--port", String(port), "--dist", dist],
    ],
  ];
  if (await preflightSlot(slot)) {
    console.log("[nerve] Using the slot's running daemon.");
  } else {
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
    const server = join(slot.repo, "packages", "workbench-server");
    const { resolve } = createRequire(join(server, "package.json"));
    commands.unshift([
      process.execPath,
      ["--import", resolve("tsx"), "src/main.ts"],
      server,
    ]);
  }
  await assertSlotPaths(slot);
  await runOwned(commands, options);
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
