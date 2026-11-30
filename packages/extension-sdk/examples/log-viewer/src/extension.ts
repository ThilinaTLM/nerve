import { defineExtension, defineNamespace } from "@nervekit/extension-sdk";
import { after, before, tail } from "./backend/logs";

export default defineExtension({
  id: "log-viewer",
  name: "Log viewer",
  description:
    "Shows a growing synthetic log in a panel with the shared log viewer.",
  icon: "layers",
  enabledByDefault: false,
  settings: { version: 1, fields: {} },
  ui: {
    panels: [
      {
        id: "log",
        label: "Log",
        icon: "scroll-text",
        entry: "src/panels/log/Log.svelte",
      },
    ],
  },
  namespaces: [
    defineNamespace({
      id: "demoLog",
      summary: "A synthetic log that gains a line every second.",
      types: "",
      methods: { tail, before, after },
    }),
  ],
});
