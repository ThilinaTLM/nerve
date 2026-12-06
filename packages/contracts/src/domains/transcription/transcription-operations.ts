import { z } from "zod";
import { defineOperation } from "../../operations/definition.js";
import { transcriptionStatusSchema } from "./transcription.js";

export const transcriptionOperationDefinitions = [
  defineOperation(
    "transcription.status",
    z.object({}).optional(),
    transcriptionStatusSchema,
    "read",
    ["workbench_server"] as const,
    "operation.transcription.status",
  ),
  /** Drops the loaded local model to return its memory; the next clip loads it again. */
  defineOperation(
    "transcription.unload",
    z.object({}).optional(),
    transcriptionStatusSchema,
    "mutation",
    ["workbench_server"] as const,
    "operation.transcription.unload",
  ),
] as const;
