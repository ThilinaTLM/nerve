import { homedir } from "node:os";
import { join, resolve } from "node:path";
import {
  repositoryRoot,
  resolveStorageSlot,
} from "../development/storage-slot.ts";
import {
  assertAllowedOptions,
  option,
  parseOptions,
} from "./home-operations.js";

const KEEP_SIGN_INS = "--keep-oauth-sign-ins";

export function resolveStorageCopyOptions(
  args: string[],
  repo = repositoryRoot,
  defaultSource = join(homedir(), ".nerve"),
) {
  const keepOAuthSignIns = args.includes(KEEP_SIGN_INS);
  const options = parseOptions(
    args.filter((arg) => arg !== "--" && arg !== KEEP_SIGN_INS),
  );
  assertAllowedOptions(options, ["--from", "--slot"]);
  const slot = resolveStorageSlot(
    options.has("--slot") ? ["--slot", option(options, "--slot")] : [],
    repo,
  );
  return {
    source: resolve(option(options, "--from", defaultSource)),
    slot,
    keepOAuthSignIns,
  };
}
