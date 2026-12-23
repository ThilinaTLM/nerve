// `pnpm gpui:web [--slot N] [--release]`: builds the GPUI client for the
// browser and serves it for a dev slot. Uses the slot's running daemon or
// starts its own, stopped with this command. The first run installs the
// `wasm-bindgen` tool the build needs into `target/web-tools`.
import { execFileSync } from "node:child_process";
import { copyFile, mkdir, readFile } from "node:fs/promises";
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

const TARGET = "wasm32-unknown-unknown";

/** The tool must match the library version in Cargo.lock exactly. */
async function wasmBindgen(gpui: string): Promise<string> {
  const lock = await readFile(join(gpui, "Cargo.lock"), "utf8");
  const version = /name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)?.[1];
  if (!version) throw new Error("Cargo.lock has no wasm-bindgen.");
  const root = join(gpui, "target", "web-tools");
  const tool = join(root, "bin", "wasm-bindgen");
  let installed = "";
  try {
    installed = execFileSync(tool, ["--version"], { encoding: "utf8" });
  } catch {
    // Not installed yet.
  }
  if (installed.trim().split(" ")[1] !== version) {
    console.log(`[nerve] Installing wasm-bindgen ${version} (once)`);
    await runCommand(
      "cargo",
      [
        "install",
        "wasm-bindgen-cli",
        "--version",
        version,
        "--locked",
        "--root",
        root,
      ],
      { cwd: gpui, env: process.env },
    );
  }
  return tool;
}

async function main(args: string[]): Promise<void> {
  const release = args.includes("--release");
  const slot = resolveStorageSlot(
    args.filter((arg) => arg !== "--" && arg !== "--release"),
  );
  const env = developmentEnvironment(slot);
  const options = { cwd: slot.repo, env };
  const gpui = join(slot.repo, "packages", "desktop-gpui");
  const port = slot.uiPort + 100;
  await createSlotParent(slot);
  await assertPortFree(port);

  const profile = release ? "release" : "web-dev";
  await runCommand("rustup", ["target", "add", TARGET], {
    ...options,
    cwd: gpui,
  });
  await runCommand(
    "cargo",
    ["build", "-p", "nerve-web", "--target", TARGET, "--profile", profile],
    { ...options, cwd: gpui },
  );
  const out = join(gpui, "target", "web", profile);
  await mkdir(out, { recursive: true });
  await runCommand(
    await wasmBindgen(gpui),
    [
      "--target",
      "web",
      "--no-typescript",
      "--out-dir",
      out,
      join(gpui, "target", TARGET, profile, "nerve_web.wasm"),
    ],
    { ...options, cwd: gpui },
  );
  await copyFile(
    join(gpui, "crates", "nerve-web", "index.html"),
    join(out, "index.html"),
  );

  const commands: OwnedCommand[] = [
    [
      process.execPath,
      [join(gpui, "scripts", "serve-web.ts"), slot.home, out, String(port)],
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
