import { z } from "zod";
import { defineOperation } from "../../operations/definition.js";
import { packIdSchema, packStateSchema } from "./packs.js";

export const packsOperationDefinitions = [
  defineOperation(
    "packs.list",
    z.object({}).optional(),
    z.object({ packs: z.array(packStateSchema) }),
    "read",
    ["workbench_server"] as const,
    "operation.packs.list",
  ),
  /** Starts a download of the pack and its missing required packs; returns at once. */
  defineOperation(
    "packs.install",
    z.object({ id: packIdSchema }),
    z.object({ pack: packStateSchema }),
    "mutation",
    ["workbench_server"] as const,
    "operation.packs.install",
  ),
  defineOperation(
    "packs.cancel",
    z.object({ id: packIdSchema }),
    z.object({ pack: packStateSchema }),
    "mutation",
    ["workbench_server"] as const,
    "operation.packs.cancel",
  ),
  defineOperation(
    "packs.remove",
    z.object({ id: packIdSchema }),
    z.object({ pack: packStateSchema }),
    "mutation",
    ["workbench_server"] as const,
    "operation.packs.remove",
  ),
] as const;
