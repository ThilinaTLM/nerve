// Bundles the sidecar: `node build.mjs [outdir]`. pi's OAuth flows and Bedrock
// become lazy chunks beside main.js (src/pi-ai-bundle-support.ts).
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const root = dirname(fileURLToPath(import.meta.url));
const repository = resolve(root, "../..");
const json = (path) => JSON.parse(readFileSync(path, "utf8"));

// Until `js/` is a pnpm workspace member with its own node_modules, pi-ai is
// taken from the package that installed the same pinned version.
const modules = [
  join(root, "node_modules"),
  join(repository, "packages/harness/node_modules"),
].find((path) => existsSync(join(path, "@earendil-works/pi-ai/package.json")));
if (!modules) throw new Error("@earendil-works/pi-ai is not installed.");

const piVersion = json(
  join(modules, "@earendil-works/pi-ai/package.json"),
).version;
const pinned = json(join(root, "package.json")).dependencies[
  "@earendil-works/pi-ai"
];
if (piVersion !== pinned)
  throw new Error(`pi-ai ${pinned} is pinned, ${piVersion} is installed.`);

const outdir = resolve(process.argv[2] ?? join(root, "dist"));
await build({
  absWorkingDir: root,
  entryPoints: ["src/main.ts"],
  outdir,
  entryNames: "[name]",
  chunkNames: "chunk-[hash]",
  bundle: true,
  splitting: true,
  format: "esm",
  platform: "node",
  target: "node24",
  nodePaths: [modules],
  define: {
    __SIDECAR_VERSION__: JSON.stringify(
      json(join(repository, "package.json")).version,
    ),
    __PI_VERSION__: JSON.stringify(piVersion),
  },
  // CommonJS dependencies call `require` for node builtins.
  banner: {
    js: 'import { createRequire as __nerveCreateRequire } from "node:module";\nconst require = __nerveCreateRequire(import.meta.url);',
  },
  legalComments: "linked",
  logLevel: "warning",
});
// The bundle is ES modules wherever it is copied.
writeFileSync(join(outdir, "package.json"), '{ "type": "module" }\n');
