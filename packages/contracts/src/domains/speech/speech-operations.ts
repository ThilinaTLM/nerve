import { z } from "zod";
import { defineOperation } from "../../operations/definition.js";
import { speechStatusSchema } from "./speech.js";

export const speechOperationDefinitions = [
  defineOperation(
    "speech.status",
    z.object({}).optional(),
    z.object({ status: speechStatusSchema }),
    "read",
    ["workbench_server"] as const,
    "operation.speech.status",
  ),
  /** Drops the loaded model to return its memory; the next reading loads it again. */
  defineOperation(
    "speech.unload",
    z.object({}).optional(),
    z.object({ status: speechStatusSchema }),
    "mutation",
    ["workbench_server"] as const,
    "operation.speech.unload",
  ),
] as const;
