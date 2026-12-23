#!/usr/bin/env node
// `npx @nervekit/web`: the Nerve server and the browser client, without a
// desktop. `nerve-web-serve` hands out the client; this program starts it and,
// unless the home already has one, the server.
import { spawn, type ChildProcess } from "node:child_process";
import { once } from "node:events";
import { accessSync, chmodSync, constants } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { version } from "../app/version.js";
import { resolveDataDir } from "../infrastructure/storage-bootstrap/index.js";
import { createPairingCode } from "./access-cli.js";
import {
  enableTunnel,
  runningServer,
  serverReady,
  serverStatus,
  serverVersion,
  startServer,
} from "./web-daemon.js";
import {
  connectLink,
  pageTailscalePort,
  parseWebOptions,
  webPlatformPackage,
  WEB_USAGE,
  type WebOptions,
} from "./web-options.js";

const STOP_TIMEOUT_MS = 10_000;
const LINK_TTL_SECONDS = 300;

async function pair(home: string, ttlSeconds: number): Promise<void> {
  const server = await runningServer(home);
  if (!server)
    throw new Error(
      `No Nerve server is running for ${home}. Start it with: npx @nervekit/web@latest`,
    );
  // A server that could not open its storage pairs, but has no status.
  const tunnel = await serverStatus(server).then(
    (status) => status.tunnel,
    () => undefined,
  );
  const code = await createPairingCode(server, {
    purpose: "browser",
    ttlSeconds,
  });
  console.log(`Pairing code:  ${code.code}  (works once, for ${ttlSeconds} s)`);
  console.log(
    `Nerve server:  ${tunnel?.state === "ready" ? tunnel.url : server.url}`,
  );
}

function webServeBinary(): string {
  // Set by `pnpm gpui:web`, which runs this checkout's build.
  if (process.env.NERVE_WEB_SERVE) return process.env.NERVE_WEB_SERVE;
  const name = webPlatformPackage(process.platform, process.arch);
  if (!name)
    throw new Error(
      `@nervekit/web runs on Linux (x64 and arm64), not on ${process.platform}-${process.arch}. Use npx @nervekit/desktop@latest instead.`,
    );
  let manifest: string;
  try {
    manifest = createRequire(import.meta.url).resolve(`${name}/package.json`);
  } catch {
    throw new Error(
      `${name} is not installed. npm skips it with --omit=optional or after an interrupted install; install @nervekit/web again.`,
    );
  }
  const binary = join(dirname(manifest), "nerve-web-serve");
  try {
    accessSync(binary, constants.X_OK);
  } catch {
    // An installer dropped the packed mode.
    chmodSync(binary, 0o755);
  }
  return binary;
}

async function serve(options: WebOptions, home: string): Promise<void> {
  const binary = webServeBinary();
  const children: { name: string; process: ChildProcess }[] = [];
  const stopping = new AbortController();
  const stop = () => stopping.abort();
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const)
    process.on(signal, stop);

  let failure: Error | undefined;
  /** The program ends when a part of it does. */
  const own = (name: string, child: ChildProcess) => {
    children.push({ name, process: child });
    const ended = (reason: string) => {
      if (!stopping.signal.aborted)
        failure ??= new Error(`${name} stopped (${reason}).`);
      stop();
    };
    child.once("error", (error) => ended(error.message));
    child.once("exit", (code, signal) => ended(signal ?? `exit code ${code}`));
  };

  try {
    let server = options.daemon ? await runningServer(home) : undefined;
    let problem: string | undefined;
    if (server) {
      const running = await serverVersion(server);
      console.log(`[nerve] Using the running Nerve server (${running}).`);
      if (running !== version)
        console.log(
          `[nerve] This is version ${version}. If the page cannot connect, update and restart that server.`,
        );
    } else if (options.daemon) {
      console.log(`[nerve] Starting the Nerve server for ${home}`);
      own("The Nerve server", startServer(home));
    }
    if (options.daemon)
      ({ server, problem } = await serverReady(home, stopping.signal));
    // A server that waits for a decision about its data has no settings yet.
    const tunnel =
      server && options.tailscale && !problem
        ? await enableTunnel(server, stopping.signal)
        : undefined;

    const pagePort = pageTailscalePort(tunnel);
    const args = ["--port", String(options.port)];
    if (options.tailscale) args.push("--tailscale-port", String(pagePort));
    if (options.dist) args.push("--dist", options.dist);
    own("The web client", spawn(binary, args, { stdio: "inherit" }));

    if (server) {
      const local = `http://127.0.0.1:${options.port}`;
      while (!(await fetch(local).catch(() => undefined))?.ok)
        await sleep(100, undefined, { signal: stopping.signal });
      const { code } = await createPairingCode(server, {
        purpose: "browser",
        ttlSeconds: LINK_TTL_SECONDS,
      });
      const page = tunnel
        ? `https://${new URL(tunnel).hostname}:${pagePort}`
        : local;
      if (problem) {
        console.error(`\n[nerve] ${problem}`);
        console.error(
          "[nerve] Open the web client below on this machine to choose how to continue.",
        );
        if (options.tailscale)
          console.error(
            "[nerve] Private access stays off until then. Start this command again afterwards to turn it on.",
          );
      }
      console.log(
        [
          "",
          `  Web client:    ${page}`,
          `  Nerve server:  ${tunnel ?? server.url}`,
          `  Pairing code:  ${code}`,
          "",
          "  Or open this link, which fills in both (once, within 5 minutes):",
          `  ${connectLink(page, tunnel ?? server.url, code)}`,
          "",
          `  Another code:  npx @nervekit/web@latest pair${options.home ? ` --home ${options.home}` : ""}`,
          "  Stop:          Ctrl+C",
          "",
        ].join("\n"),
      );
    }
    if (!stopping.signal.aborted) await once(stopping.signal, "abort");
  } catch (error) {
    // A wait cut short by the stop is not a failure of its own.
    if (!stopping.signal.aborted) failure = error as Error;
    stop();
  }
  await Promise.all(children.map(({ process }) => end(process)));
  if (failure) throw failure;
}

async function end(child: ChildProcess): Promise<void> {
  if (child.pid === undefined) return;
  if (child.exitCode !== null || child.signalCode !== null) return;
  const exited = once(child, "exit");
  child.kill("SIGTERM");
  const timer = setTimeout(() => child.kill("SIGKILL"), STOP_TIMEOUT_MS);
  await exited;
  clearTimeout(timer);
}

async function main(): Promise<void> {
  const options = parseWebOptions(process.argv.slice(2));
  const home = resolveDataDir(options.home ?? process.env.NERVE_HOME);
  switch (options.command) {
    case "help":
      return void process.stdout.write(WEB_USAGE);
    case "version":
      return console.log(`@nervekit/web ${version}`);
    case "pair":
      return pair(home, options.ttlSeconds);
    case "serve":
      return serve(options, home);
  }
}

main().then(
  () => process.exit(0),
  (error: unknown) => {
    console.error(`[nerve] ${error instanceof Error ? error.message : error}`);
    process.exit(1);
  },
);
