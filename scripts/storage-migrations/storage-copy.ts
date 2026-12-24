import {
  assertSlotPaths,
  createSlotParent,
} from "../development/storage-slot.ts";
import { cloneNerveHome } from "./home-operations.js";
import { resolveStorageCopyOptions } from "./storage-copy-options.js";

try {
  const { source, slot, keepOAuthSignIns } = resolveStorageCopyOptions(
    process.argv.slice(2),
  );
  await createSlotParent(slot);
  console.log(`Copying stopped Nerve home ${source} to ${slot.home}`);
  const removed = await cloneNerveHome({
    source,
    destination: slot.home,
    keepOAuthSignIns,
  });
  await assertSlotPaths(slot);
  console.log(
    `Created disposable storage slot ${slot.slot}. Start pnpm desktop:dev --slot ${slot.slot} or pnpm dev --slot ${slot.slot}.`,
  );
  console.log(
    keepOAuthSignIns
      ? "OAuth sign-ins were kept. Refreshing one in the copy can sign the source out."
      : `Removed OAuth sign-ins: ${removed.providers.length} provider(s), ${removed.accounts.length} account(s). Sign in again in the copy if you need them.`,
  );
  console.warn(
    "Copied credentials and project paths can still access real providers and files; this is storage isolation, not a sandbox.",
  );
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exitCode = 1;
}
