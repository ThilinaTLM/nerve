import { definePublicEvent } from "../../events/definition.js";
import { transcriptionChangedEventSchema } from "./transcription.js";

export const transcriptionEventDefinitions = [
  /** Dictation readiness or the local engine status changed. */
  definePublicEvent("transcription.changed", transcriptionChangedEventSchema, {
    allowedSourceRoles: ["workbench_server"] as const,
    delivery: "ephemeral",
  }),
];
