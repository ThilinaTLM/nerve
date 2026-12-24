import { HomeAdmissionError } from "@nervekit/contracts/settings";
import { chmod, mkdir, readFile, rm } from "node:fs/promises";
import { dirname } from "node:path";
import { atomicWriteFile } from "./file-mutations.js";
import { pathExists, writeTextFileIfMissing } from "./json.js";
import { storagePaths } from "./paths.js";
import { inspectNerveHome, isFreshNerveHome } from "./state-layout.js";

export type LocalTokenResult =
  | { ok: true; token: string }
  | { ok: false; code: "TOKEN_MISSING" | "TOKEN_EMPTY"; message: string }
  | { ok: false; code: "HOME_UNSUPPORTED"; message: string };

/**
 * Resolve the local API token before any migration runs, so the server can
 * authenticate lifecycle requests while storage upgrades.
 *
 * - Fresh (missing/empty) home: create the token with 0600 permissions.
 * - Existing home, including a legacy home not yet migrated: the token must
 *   exist. Every released layout keeps it at `secrets/daemon-token`, and
 *   migrations never move it, so a missing token is an error.
 * - Unsupported home: no file is written; the storage phase reports why.
 */
export async function ensureLocalToken(
  home: string,
): Promise<LocalTokenResult> {
  const paths = storagePaths(home);
  const inspection = await inspectNerveHome(home);
  if (inspection.kind === "unsupported") {
    return {
      ok: false,
      code: "HOME_UNSUPPORTED",
      message: new HomeAdmissionError(inspection.failureKind, inspection.reason)
        .message,
    };
  }
  // An interrupted first start of an earlier version can leave an empty file.
  if (
    (await pathExists(paths.localTokenPath)) &&
    !(await readFile(paths.localTokenPath, "utf8")).trim() &&
    (await isFreshNerveHome(home))
  )
    await rm(paths.localTokenPath);
  if (!(await pathExists(paths.localTokenPath))) {
    if (inspection.kind === "current") {
      return {
        ok: false,
        code: "TOKEN_MISSING",
        message: "Nerve daemon token is missing.",
      };
    }
    const token = generateLocalToken();
    await mkdir(dirname(paths.localTokenPath), {
      recursive: true,
      mode: 0o700,
    });
    await writeTextFileIfMissing(paths.localTokenPath, `${token}\n`, 0o600);
  }
  await chmod(paths.localTokenPath, 0o600).catch(() => undefined);
  const token = (await readFile(paths.localTokenPath, "utf8")).trim();
  if (!token) {
    return {
      ok: false,
      code: "TOKEN_EMPTY",
      message: `The local authentication token at ${paths.localTokenPath} is empty.`,
    };
  }
  return { ok: true, token };
}

export function generateLocalToken(): string {
  return `nt_${Buffer.from(crypto.getRandomValues(new Uint8Array(32))).toString("base64url")}`;
}

/** Replace `secrets/daemon-token` atomically (0600) and return the new value. */
export async function rotateLocalToken(home: string): Promise<string> {
  const paths = storagePaths(home);
  const token = generateLocalToken();
  await mkdir(dirname(paths.localTokenPath), { recursive: true, mode: 0o700 });
  await atomicWriteFile(paths.localTokenPath, `${token}\n`, {
    mode: 0o600,
    durability: "directory",
  });
  return token;
}
