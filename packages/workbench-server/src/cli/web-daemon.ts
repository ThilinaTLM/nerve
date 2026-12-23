import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import { existsSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import type { TunnelStatus } from "@nervekit/contracts/access";
import type {
  ServerHealth,
  ServerLifecycle,
  StatusResponse,
} from "@nervekit/contracts/status";
import { protocolRequest } from "@nervekit/protocol/adapters";
import { SHUTDOWN_ON_STDIN_CLOSE_ENV } from "../shutdown-on-stdin-close.js";
import { type LocalServer, localServer } from "./access-cli.js";
import { recoverableInBrowser, tunnelProblemText } from "./web-options.js";

const POLL_MS = 250;
/** The first certificate of a tailnet name takes tens of seconds. */
const TUNNEL_TIMEOUT_MS = 120_000;
const DEFAULT_MAX_OLD_SPACE_MB = 4096;

async function get<T>(server: LocalServer, path: string): Promise<T> {
  const reply = await fetch(`${server.url}${path}`, {
    headers: { authorization: `Bearer ${server.token}` },
    signal: AbortSignal.timeout(5_000),
  });
  if (!reply.ok) throw new Error(`${path} returned ${reply.status}.`);
  return (await reply.json()) as T;
}

/** The home's server, if one answers and accepts this home's token. */
export async function runningServer(
  home: string,
): Promise<LocalServer | undefined> {
  const server = await localServer(home);
  if (!server) return undefined;
  try {
    await get(server, "/api/health");
    return server;
  } catch {
    return undefined;
  }
}

/** Starts the server beside this file: `dist/daemon.js` in the npm package. */
export function startServer(home: string): ChildProcess {
  const bundled = fileURLToPath(new URL("./daemon.js", import.meta.url));
  const main = existsSync(bundled)
    ? bundled
    : fileURLToPath(new URL("../main.js", import.meta.url));
  const heap =
    Number(process.env.NERVE_DAEMON_MAX_OLD_SPACE_MB) ||
    DEFAULT_MAX_OLD_SPACE_MB;
  const env: NodeJS.ProcessEnv = {
    ...process.env,
    NERVE_HOME: home,
    // The server stops when this process is gone, however it ended.
    [SHUTDOWN_ON_STDIN_CLOSE_ENV]: "1",
  };
  delete env.NERVE_DAEMON_TOKEN;
  const node = [process.execPath, `--max-old-space-size=${heap}`, main];
  const scope = delegatedScope();
  if (scope) env.NERVE_LINUX_DELEGATED_CGROUP = "1";
  const [command, ...args] = [...scope, ...node] as [string, ...string[]];
  return spawn(command, args, { env, stdio: ["pipe", "inherit", "inherit"] });
}

/**
 * A systemd scope lets the server contain what agents start, as under the
 * desktop apps. Containers and some servers have no user systemd; the server
 * then runs without it.
 */
function delegatedScope(): string[] {
  if (
    process.env.NERVE_ALLOW_UNCONTAINED_PROCESSES === "1" ||
    process.env.NERVE_CGROUP_ROOT
  )
    return [];
  const scope = ["--user", "--scope", "--quiet", "--collect"];
  const probe = spawnSync("systemd-run", [...scope, "true"], {
    stdio: "ignore",
    timeout: 5_000,
  });
  if (probe.status !== 0) return [];
  return ["systemd-run", ...scope, "--property=Delegate=yes", "--"];
}

/**
 * Waits through start and storage upgrades. A failed upgrade that the page can
 * resolve returns its reason as `problem`; any other failure throws it.
 */
export async function serverReady(
  home: string,
  signal: AbortSignal,
): Promise<{ server: LocalServer; problem?: string }> {
  let shown = "";
  for (;;) {
    const server = await runningServer(home);
    if (server) {
      const lifecycle = await get<ServerLifecycle>(
        server,
        "/api/lifecycle",
      ).catch(() => undefined);
      if (lifecycle?.state === "ready") return { server };
      if (lifecycle?.state === "failed") {
        const { failure } = lifecycle;
        // The message of a failed upgrade names its report.
        const problem = `The Nerve server could not start: ${failure?.message ?? lifecycle.message}`;
        if (recoverableInBrowser(failure)) return { server, problem };
        throw new Error(problem);
      }
      if (lifecycle?.state === "upgrading" && lifecycle.message !== shown) {
        shown = lifecycle.message;
        console.log(`[nerve] ${shown}…`);
      }
    }
    await sleep(POLL_MS, undefined, { signal });
  }
}

/** Unlike the status, answered while storage is not open. */
export async function serverVersion(server: LocalServer): Promise<string> {
  return (await get<ServerHealth>(server, "/api/health")).version;
}

export async function serverStatus(
  server: LocalServer,
): Promise<StatusResponse> {
  return (await get<{ status: StatusResponse }>(server, "/api/client-config"))
    .status;
}

/** Turns on the saved private access setting; returns the tailnet address. */
export async function enableTunnel(
  server: LocalServer,
  signal: AbortSignal,
): Promise<string> {
  let status: TunnelStatus = (await serverStatus(server)).tunnel;
  if (status.state === "ready") return status.url;
  console.log("[nerve] Turning on private access through Tailscale…");
  await protocolRequest(
    "settings.update",
    { application: { network: { tunnel: { enabled: true } } } },
    {
      apiPath: `${server.url}/api/protocol/v1`,
      source: { role: "ui", id: "nerve-web", instanceId: "nerve-web" },
      fetch: (input, init) => {
        const headers = new Headers(init?.headers);
        headers.set("authorization", `Bearer ${server.token}`);
        return fetch(input, { ...init, headers });
      },
    },
  );
  const deadline = Date.now() + TUNNEL_TIMEOUT_MS;
  while (Date.now() < deadline) {
    await sleep(POLL_MS, undefined, { signal });
    status = (await serverStatus(server)).tunnel;
    if (status.state === "ready") return status.url;
    if (status.state === "problem")
      throw new Error(tunnelProblemText(status.problem));
  }
  throw new Error("Tailscale did not answer in time. Try again.");
}
