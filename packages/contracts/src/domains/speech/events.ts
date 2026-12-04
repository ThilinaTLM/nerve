import { definePublicEvent } from "../../events/definition.js";
import { speechChangedEventSchema } from "./speech.js";

export const speechEventDefinitions = [
  definePublicEvent("speech.changed", speechChangedEventSchema, {
    allowedSourceRoles: ["workbench_server"] as const,
    delivery: "ephemeral",
    coalescing: { strategy: "latest_by_scope" },
    scope: [],
  }),
];
