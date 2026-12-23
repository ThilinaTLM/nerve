import { readFile, realpath } from "node:fs/promises";
import { daemonFileSchema } from "@nervekit/contracts/status";
import {
  pairingPurposeSchema,
  type PairingCode,
  type PairingCodeCreateRequest,
} from "@nervekit/contracts/access";
import {
  resolveDataDir,
  storagePaths,
} from "../infrastructure/storage-bootstrap/index.js";

/**
 * `node dist/main.js pair [--purpose mobile|browser|desktop] [--ttl SECONDS]`
 *
 * Filesystem-gated like the local token: it authenticates to the running daemon
 * with `secrets/daemon-token` (same OS user), over loopback.
 */
export function isAccessCliCommand(argv: readonly string[]): boolean {
  return argv[0] === "pair";
}

interface Output {
  log(line: string): void;
  error(line: string): void;
}

function flag(argv: readonly string[], name: string): string | undefined {
  const index = argv.indexOf(name);
  return index >= 0 ? argv[index + 1] : undefined;
}

/** How a program on this machine reaches a home's server as its owner. */
export interface LocalServer {
  url: string;
  token: string;
}

/** The server `daemon.json` names; it may have stopped since. */
export async function localServer(
  home: string,
): Promise<LocalServer | undefined> {
  const paths = storagePaths(home);
  try {
    const daemon = daemonFileSchema.parse(
      JSON.parse(await readFile(paths.daemonPath, "utf8")),
    );
    // A copied home still names the server of the home it came from.
    if ((await realpath(daemon.dataDir)) !== (await realpath(home)))
      return undefined;
    // Without a token the server cannot open the home, and answers only why.
    const token = await readFile(paths.localTokenPath, "utf8").then(
      (text) => text.trim(),
      () => "",
    );
    // The CLI runs on the daemon host: always talk to loopback.
    return { url: `http://127.0.0.1:${daemon.port}`, token };
  } catch {
    return undefined;
  }
}

export async function createPairingCode(
  endpoint: LocalServer,
  request: PairingCodeCreateRequest,
): Promise<PairingCode> {
  const path = "/api/access/pairing-codes";
  const response = await fetch(`${endpoint.url}${path}`, {
    method: "POST",
    headers: {
      authorization: `Bearer ${endpoint.token}`,
      "content-type": "application/json",
    },
    body: JSON.stringify(request),
  });
  const payload = (await response.json().catch(() => ({}))) as {
    error?: { message?: string };
  };
  if (!response.ok) {
    throw new Error(
      payload.error?.message ?? `Request failed (${response.status})`,
    );
  }
  return payload as PairingCode;
}

function printCode(code: PairingCode, out: Output): void {
  const minutes = Math.max(
    1,
    Math.round((code.expiresAt - Date.now()) / 60_000),
  );
  out.log(`Pairing code: ${code.code}`);
  out.log(
    `Valid for about ${minutes} minute${minutes === 1 ? "" : "s"}, single use.`,
  );
  if (code.links.length > 0) {
    for (const link of code.links) out.log(`Open (${link.label}): ${link.url}`);
  } else
    out.log(
      "Open the Nerve web UI on the new device and choose “Pair this device”, or scan the QR from Settings → Devices.",
    );
}

export async function runAccessCli(
  argv: readonly string[],
  out: Output = { log: console.log, error: console.error },
): Promise<number> {
  const endpoint = await localServer(resolveDataDir());
  try {
    if (!endpoint) {
      out.error("No running Nerve daemon found for this home. Start it first.");
      return 1;
    }
    const purpose = pairingPurposeSchema.parse(
      flag(argv, "--purpose") ?? "browser",
    );
    const ttl = flag(argv, "--ttl");
    printCode(
      await createPairingCode(endpoint, {
        purpose,
        ...(ttl ? { ttlSeconds: Number(ttl) } : {}),
      }),
      out,
    );
    return 0;
  } catch (error) {
    out.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
}
