// The Vitest setup `nerve-ext test` uses unless the project has its own vitest or vite config.
import { defineConfig } from "vitest/config";

export default defineConfig({
  logLevel: "error",
  test: {
    server: { deps: { inline: [/@nervekit\//] } },
  },
});
