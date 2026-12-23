import { normalizeHostname } from "../../adapters/http/host-allowlist.js";
import { isLoopbackAddress } from "../../infrastructure/network/client-address.js";

/** Extra origins from `NERVE_ALLOWED_ORIGINS` (comma separated). */
function configuredOrigins(env: NodeJS.ProcessEnv): string[] {
  return (env.NERVE_ALLOWED_ORIGINS ?? "")
    .split(",")
    .map((entry) => entry.trim().replace(/\/$/, "").toLowerCase())
    .filter(Boolean);
}

/**
 * Whether a page at `origin` may use this daemon although the daemon did not
 * serve it: a web client on the visitor's own machine, or a configured origin.
 * Such a page never acts through cookies or the local token. It must present a
 * device credential it was given (`AccessGate`), so any other page on that
 * machine gains nothing.
 */
export function isWebClientOrigin(
  origin: string | null | undefined,
  env: NodeJS.ProcessEnv = process.env,
): boolean {
  if (!origin || origin === "null") return false;
  let url: URL;
  try {
    url = new URL(origin);
  } catch {
    return false;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return false;
  const host = normalizeHostname(url.host);
  if (host === "localhost" || isLoopbackAddress(host)) return true;
  return configuredOrigins(env).includes(url.origin);
}
