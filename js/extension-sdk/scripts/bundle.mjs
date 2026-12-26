// Emits `dist/*.js`: esbuild bundles the SDK's entries. Dependencies
// stay an import, resolved from the SDK's own dependencies at runtime.
import { build } from "esbuild";

await build({
  entryPoints: ["src/index.ts", "src/testing.ts", "src/cli.ts"],
  outdir: "dist",
  bundle: true,
  splitting: true,
  format: "esm",
  platform: "node",
  target: "node24",
  legalComments: "none",
  logLevel: "warning",
  external: [
    "@nervekit/extension-api",
    "@nervekit/extension-api/*",
    "esbuild",
    "typescript",
    "vitest",
    "zod",
  ],
});
