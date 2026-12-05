import { definePublicEvent } from "../../events/definition.js";
import { transcriptionStatusSchema } from "./transcription.js";

export const transcriptionEventDefinitions = [
  /** Dictation readiness or the local engine status changed. */
  definePublicEvent("transcription.changed", transcriptionStatusSchema, {
    allowedSourceRoles: ["workbench_server"] as const,
    delivery: "ephemeral",
  }),
];
