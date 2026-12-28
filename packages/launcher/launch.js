// What `npx @nervekit/desktop`, `server` and `web` run: find this platform's
// binaries and start them with this Node. Plain Node, no dependencies.
// Arguments are not translated here, except `--home` of the server.
import { spawn } from "node:child_process";
import { accessSync, chmodSync, constants, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { platformBinaries } from "./platform.js";

const usage = {
  desktop: (name) => `Usage:
  npx ${name}@latest [options]

Options:
  --local               Use the local server, not a saved remote one
  --connect <url>       Connect to a remote server
  --pair-code <code>    With --connect: the pairing code
  --host <host>         Address the local server listens on
  --port <port>         HTTP port of the local server
  --https-port <port>   HTTPS port of the local server
  --allow-remote        Let other devices connect
  --mobile-https        Serve HTTPS for phones
  --home <dir>          Nerve home (default: $NERVE_HOME or ~/.nerve)
  --attach              Only connect to a running server; never start one
  --theme <name>        nerve-light, nerve-dark, melange-*, graphite, indigo
  --size <WxH>          Initial window size
`,
  server: (name) => `Usage:
  npx ${name}@latest [options]        Run the Nerve server, without a desktop app
  npx ${name}@latest pair [options]   Print a pairing code for the server on this machine

Options:
  --host <host>         Address to listen on (default 127.0.0.1)
  --port <port>         HTTP port (default 3747)
  --https-port <port>   HTTPS port, with --mobile-https
  --allow-remote        Let other devices connect
  --mobile-https        Serve HTTPS for phones
  --public-url <url>    The address of the proxy in front of the server
  --home <dir>          Nerve home (default: $NERVE_HOME or ~/.nerve)
  --ttl <seconds>       With pair: how long the code works, 30 to 300 (default 120)
`,
  web: (name) => `Usage:
  npx ${name}@latest [options]        Run the Nerve server and the web client
  npx ${name}@latest pair [options]   Print a pairing code for the server on this machine

Options:
  --tailscale       Let your other devices in, over Tailscale
  --no-daemon       Serve only the web client, without a Nerve server
  --port <port>     Port of the web client on this machine (default 3750)
  --home <dir>      Nerve home (default: $NERVE_HOME or ~/.nerve)
  --ttl <seconds>   With pair: how long the code works, 30 to 300 (default 120)

A Nerve server that already runs for the home is used as it is. Otherwise one is
started, and stopped again with this command.
`,
};

/** Set for development only; a released program must not inherit them. */
const developmentVariables = [
  "NERVE_DEV_SCRIPTED_PROVIDER",
  "NERVE_DESKTOP_DEV_SLOT",
  "NERVE_ASSETS_DIR",
];

export class LaunchError extends Error {}

/** npm keeps the packed mode, but restore it when an installer dropped it. */
export function ensureExecutable(path, fs = { accessSync, chmodSync }) {
  try {
    fs.accessSync(path, constants.X_OK);
  } catch {
    try {
      fs.chmodSync(path, 0o755);
    } catch {
      throw new LaunchError(
        `${path} is not executable and cannot be changed. Run: sudo chmod +x "${path}"`,
      );
    }
  }
}

/**
 * The program to run for `entry`, with its arguments and environment.
 * `resolve(name)` returns the folder of an installed package.
 */
export function plan({
  entry,
  name,
  args,
  env,
  resolve,
  platform = process.platform,
  arch = process.arch,
  glibc = hasGlibc(),
  executable = ensureExecutable,
}) {
  const found = platformBinaries(entry, platform, arch);
  if (!found) {
    const instead =
      entry === "web" && platform !== "linux"
        ? " Use npx @nervekit/desktop@latest instead."
        : "";
    throw new LaunchError(
      `${name} is not available for ${platform}-${arch}.${instead}`,
    );
  }
  if (platform === "linux" && !glibc)
    throw new LaunchError(
      `${name} needs glibc. Linux distributions with musl, such as Alpine, are not supported.`,
    );
  const path = ({ name: dependency, binary }) => {
    let folder;
    try {
      folder = resolve(dependency);
    } catch {
      throw new LaunchError(
        `${dependency} is not installed. npm skips optional dependencies when installing with --omit=optional or when the install was interrupted; reinstall ${name}.`,
      );
    }
    const file = join(folder, binary);
    if (platform !== "win32") executable(file);
    return file;
  };
  const server = path(found.server);
  const client = found.client && path(found.client);
  const environment = { ...env, NERVE_NODE: process.execPath };
  for (const variable of developmentVariables) delete environment[variable];
  if (entry === "server") {
    const home = homeOption(args);
    if (home) environment.NERVE_HOME = home;
    return { program: server, args, env: environment };
  }
  return entry === "desktop"
    ? {
        program: client,
        args: ["--server", server, ...args],
        env: environment,
      }
    : {
        program: server,
        args: ["web", "--web-serve", client, ...args],
        env: environment,
      };
}

/** The server takes its home from the environment only. */
function homeOption(args) {
  const at = args.findIndex(
    (arg) => arg === "--home" || arg.startsWith("--home="),
  );
  if (at < 0) return undefined;
  const home =
    args[at] === "--home" ? args[at + 1] : args[at].slice("--home=".length);
  if (!home || home.startsWith("--"))
    throw new LaunchError("--home needs a directory.");
  return home;
}

function hasGlibc() {
  if (process.platform !== "linux") return false;
  return Boolean(process.report.getReport().header.glibcVersionRuntime);
}

/** What `--help` or `--version` prints, if the arguments ask for it. */
export function information(entry, manifest, args) {
  if (args.includes("--version") || args.includes("-v"))
    return `${manifest.name} ${manifest.version}\n`;
  if (args.includes("--help") || args.includes("-h"))
    return `${manifest.name} ${manifest.version}\n\n${usage[entry](manifest.name)}`;
  return undefined;
}

export function main(entry, launcherUrl) {
  const require = createRequire(launcherUrl);
  const root = dirname(fileURLToPath(launcherUrl));
  const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  const args = process.argv.slice(2).filter((arg) => arg !== "--");
  const text = information(entry, manifest, args);
  if (text !== undefined) {
    process.stdout.write(text);
    return;
  }
  if (Number(process.versions.node.split(".")[0]) < 24) {
    console.error(
      `${manifest.name} needs Node.js 24 or newer; this is ${process.versions.node}. Install it from https://nodejs.org.`,
    );
    process.exitCode = 1;
    return;
  }
  let command;
  try {
    command = plan({
      entry,
      name: manifest.name,
      args,
      env: process.env,
      resolve: (name) => dirname(require.resolve(`${name}/package.json`)),
    });
  } catch (error) {
    if (!(error instanceof LaunchError)) throw error;
    console.error(error.message);
    process.exitCode = 1;
    return;
  }
  forward(
    spawn(command.program, command.args, {
      env: command.env,
      stdio: "inherit",
      windowsHide: false,
    }),
  );
}

/** Passes on the child's exit code and signal. */
export function forward(child, host = process) {
  // The terminal signals the whole group: stay until the child has stopped.
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
    const relay = () => child.kill(signal);
    host.on(signal, relay);
    child.once("exit", () => host.removeListener(signal, relay));
  }
  child.once("exit", (code, signal) => {
    if (signal) host.kill(host.pid, signal);
    else host.exitCode = code ?? 0;
  });
  child.once("error", (error) => {
    console.error(error.message);
    host.exitCode = 1;
  });
}
