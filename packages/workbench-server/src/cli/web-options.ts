import { parseArgs } from "node:util";
import type { TunnelProblem } from "@nervekit/contracts/access";
import type { ServerLifecycleFailure } from "@nervekit/contracts/status";

export const WEB_USAGE = `Usage:
  npx @nervekit/web@latest [options]        Run the Nerve server and the web client
  npx @nervekit/web@latest pair [options]   Print a pairing code for the server on this machine

Options:
  --tailscale       Let your other devices in, over Tailscale
  --no-daemon       Serve only the web client, without a Nerve server
  --port <port>     Port of the web client on this machine (default 3750)
  --home <dir>      Nerve home (default: $NERVE_HOME or ~/.nerve)
  --ttl <seconds>   With pair: how long the code works, 30 to 300 (default 120)

A Nerve server that already runs for the home is used as it is. Otherwise one is
started, and stopped again with this command.
`;

export interface WebOptions {
  command: "serve" | "pair" | "help" | "version";
  daemon: boolean;
  tailscale: boolean;
  port: number;
  ttlSeconds: number;
  home?: string;
  /** A client build on disk instead of the embedded one (development). */
  dist?: string;
}

export function parseWebOptions(argv: readonly string[]): WebOptions {
  const { values, positionals } = parseArgs({
    args: argv.filter((arg) => arg !== "--"),
    allowPositionals: true,
    options: {
      tailscale: { type: "boolean", default: false },
      "no-daemon": { type: "boolean", default: false },
      port: { type: "string", default: "3750" },
      home: { type: "string" },
      dist: { type: "string" },
      ttl: { type: "string", default: "120" },
      help: { type: "boolean", short: "h", default: false },
      version: { type: "boolean", short: "v", default: false },
    },
  });
  const [command, ...extra] = positionals;
  if ((command !== undefined && command !== "pair") || extra.length > 0)
    throw new Error(`Unknown command: ${positionals.join(" ")}`);
  return {
    command: values.help
      ? "help"
      : values.version
        ? "version"
        : command === "pair"
          ? "pair"
          : "serve",
    daemon: !values["no-daemon"],
    tailscale: values.tailscale,
    port: integer("--port", values.port, 1, 65_535),
    ttlSeconds: integer("--ttl", values.ttl, 30, 300),
    home: values.home,
    dist: values.dist,
  };
}

function integer(name: string, text: string, min: number, max: number) {
  const value = Number(text);
  if (!Number.isInteger(value) || value < min || value > max)
    throw new Error(`${name} needs a number from ${min} to ${max}.`);
  return value;
}

/** The `@nervekit/web-linux-<arch>` package with this machine's `nerve-web-serve`. */
export function webPlatformPackage(
  platform: NodeJS.Platform,
  arch: string,
): string | undefined {
  return platform === "linux" && (arch === "x64" || arch === "arm64")
    ? `@nervekit/web-linux-${arch}`
    : undefined;
}

/** The page's Tailscale port: one the server does not use itself. */
export function pageTailscalePort(serverUrl: string | undefined): number {
  return serverUrl && new URL(serverUrl).port === "8443" ? 10_000 : 8443;
}

/** Whether the web client offers a way on from this failed start. */
export function recoverableInBrowser(
  failure: ServerLifecycleFailure | undefined,
): boolean {
  return failure?.retryable === true || failure?.rollbackAvailable === true;
}

/** A link that fills in the page's form. */
export function connectLink(page: string, server: string, code: string) {
  return `${page}/#server=${server}&pair=${code}`;
}

/** What to do about a tunnel problem, for a terminal. */
export function tunnelProblemText(problem: TunnelProblem): string {
  switch (problem.code) {
    case "not_installed":
      return "Tailscale is not installed: https://tailscale.com/download";
    case "not_running":
      return "Tailscale is not running. Start it and sign in: sudo tailscale up";
    case "no_magic_dns":
      return "Turn on MagicDNS for your tailnet: https://login.tailscale.com/admin/dns";
    case "serve_not_enabled":
      return `Turn on Tailscale Serve and HTTPS for your tailnet: ${problem.approvalUrl ?? "https://login.tailscale.com/admin/dns"}`;
    case "permission_denied":
      return "Tailscale needs a one-time permission: sudo tailscale set --operator=$USER";
    case "port_in_use":
      return `Another service uses port ${problem.httpsPort} on Tailscale. Choose another port for Nerve in Settings → Remote access.`;
    case "funnel_enabled":
      return `Tailscale Funnel exposes Nerve to the internet. Turn it off: tailscale funnel --https=${problem.httpsPort} off`;
    case "entry_changed":
      return "The Tailscale Serve setup changed while Nerve was using it.";
    case "command_failed":
      return `Tailscale returned an error: ${problem.detail}`;
  }
}
