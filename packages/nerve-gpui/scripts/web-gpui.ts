// `pnpm gpui:web [--slot N] [--release] [web args]`: this checkout's
// `npx @nervekit/web` for a dev slot. Builds the browser client and the server,
// then runs the same launcher; other arguments go to it (`--tailscale`,
// `--no-daemon`, `pair`).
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
import { runCommand } from "../../../scripts/development/owned-processes.ts";
import { buildWeb } from "./build-web.ts";

async function main(args: string[]): Promise<void> {
  const rest = args.filter((arg) => arg !== "--" && arg !== "--release");
  const index = rest.indexOf("--slot");
  const slot = resolveStorageSlot(index < 0 ? [] : rest.splice(index, 2));
  const env = developmentEnvironment(slot);
  const options = { cwd: slot.repo, env };
  const gpui = join(slot.repo, "packages", "nerve-gpui");
  const web = join(slot.repo, "packages", "workbench-server/dist/cli/web.js");
  const launch = (launcherArgs: string[]) =>
    runCommand(process.execPath, [web, ...launcherArgs], {
      ...options,
      env: {
        ...env,
        NERVE_WEB_SERVE: join(gpui, "target/debug/nerve-web-serve"),
      },
    });
  await createSlotParent(slot);
  // Needs only the running server, so nothing is built.
  if (rest.includes("pair")) return launch(rest);

  const port = String(slot.uiPort + 100);
  await assertPortFree(Number(port));
  const release = args.includes("--release");
  const dist = await buildWeb(release ? "release" : "web-dev", env);
  await runCommand("cargo", ["build", "-p", "nerve-web-serve"], {
    ...options,
    cwd: gpui,
  });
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
  if (!rest.includes("--no-daemon") && !(await preflightSlot(slot))) {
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
  await launch(["--port", port, "--dist", dist, ...rest]);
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
