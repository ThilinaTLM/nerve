import { definePublicEvent } from "../../events/definition.js";
import { packsChangedEventSchema } from "./packs.js";

export const packsEventDefinitions = [
  definePublicEvent("packs.changed", packsChangedEventSchema, {
    allowedSourceRoles: ["workbench_server"] as const,
    delivery: "ephemeral",
    coalescing: { strategy: "latest_by_scope" },
    scope: ["pack.id"],
  }),
];
