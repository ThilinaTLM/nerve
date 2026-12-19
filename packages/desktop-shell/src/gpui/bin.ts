#!/usr/bin/env node
// Node launcher of the experimental GPUI build (`npx @nervekit/desktop@next-gpui`).
// Runs this platform's `nerve-gpui` binary without Electron. The client uses
// the home's running daemon or starts the bundled one (`dist/daemon.js`) with
// this Node, and stops it when the window closes.

import { spawn } from "node:child_process";
import { chmodSync, constants, accessSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gpuiPlatformPackage } from "./platform.js";

const require = createRequire(import.meta.url);

interface PackageManifest {
  name: string;
  version: string;
}

// The bundle flattens everything into <packageRoot>/dist.
const manifest = require("../package.json") as PackageManifest;
const publicLauncher = "@nervekit/desktop@next-gpui";
const forwardedArgs = process.argv.slice(2).filter((arg) => arg !== "--");

if (forwardedArgs.includes("--version") || forwardedArgs.includes("-v")) {
  process.stdout.write(`${manifest.name} ${manifest.version}\n`);
  process.exit(0);
}

if (forwardedArgs.includes("--help") || forwardedArgs.includes("-h")) {
  process.stdout.write(
    [
      `${manifest.name} ${manifest.version} (experimental native client)`,
      "",
      "Usage:",
      `  npx ${publicLauncher} [-- <app args>]`,
      "  nerve-desktop [<app args>]",
      "",
      "App args:",
      "  --home <dir>      Nerve home (default: $NERVE_HOME or ~/.nerve)",
      "  --attach          Only connect to a running daemon; never start one",
      "  --theme <name>    nerve-light, nerve-dark, melange-*, graphite, indigo",
      "  --size <WxH>      Initial window size",
      "",
      "The client uses the home's running daemon, or starts its own and stops it on exit.",
      "",
    ].join("\n"),
  );
  process.exit(0);
}

const binary = resolveBinary();
const daemon = fileURLToPath(new URL("./daemon.js", import.meta.url));

const child = spawn(binary, ["--server", daemon, ...forwardedArgs], {
  // The client starts the daemon with this Node, the one npx runs.
  env: { ...process.env, NERVE_NODE: process.execPath },
  stdio: "inherit",
  windowsHide: false,
});

child.on("exit", (code, signal) => {
  if (signal) {
    process.kill(process.pid, signal);
    return;
  }
  process.exit(code ?? 0);
});

child.on("error", (error) => {
  console.error(error);
  process.exit(1);
});

function resolveBinary(): string {
  const platformPackage = gpuiPlatformPackage(process.platform, process.arch);
  if (!platformPackage) {
    console.error(
      `The GPUI build is not available for ${process.platform}-${process.arch}. Use npx @nervekit/desktop@next instead.`,
    );
    process.exit(1);
  }
  let packageRoot: string;
  try {
    packageRoot = dirname(
      require.resolve(`${platformPackage.name}/package.json`),
    );
  } catch {
    console.error(
      `${platformPackage.name} is not installed. npm skips optional dependencies when installing with --omit=optional or when the install was interrupted; reinstall ${publicLauncher}.`,
    );
    process.exit(1);
  }
  const binary = join(packageRoot, platformPackage.binary);
  if (process.platform !== "win32") ensureExecutable(binary);
  return binary;
}

/** npm keeps the packed mode, but restore it when an installer dropped it. */
function ensureExecutable(path: string) {
  try {
    accessSync(path, constants.X_OK);
  } catch {
    chmodSync(path, 0o755);
  }
}
