// node crates/nerve-extensions/js/build.mjs
// Builds the scripts the extension host evaluates and the built-in extensions' files into
// `../assets`. The output is checked in, so building Nerve needs no Node.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { cp, mkdir, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createContext, runInContext } from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../../..");
const assets = join(here, "../assets");
const store = join(root, "node_modules/.pnpm");

/** The directory of an installed package, at an exact version. */
function installed(name, version) {
  const prefix = `${name.replace("/", "+")}@${version}`;
  const found = readdirSync(store).find(
    (entry) => entry === prefix || entry.startsWith(`${prefix}_`),
  );
  if (!found) throw new Error(`${name}@${version} is not installed.`);
  return join(store, found, "node_modules", name);
}

const { build } = createRequire(join(root, "package.json"))(
  installed("esbuild", "0.28.1"),
);

/** The modules extension sources import that are not files beside them. */
function modules(extensionApi) {
  return {
    name: "modules",
    setup(builder) {
      builder.onResolve({ filter: /^@nervekit\/extension-api$/ }, () =>
        extensionApi
          ? { path: join(root, "packages/extension-api/src/index.ts") }
          : { path: "extension-api", namespace: "nerve" },
      );
      builder.onResolve({ filter: /^@nervekit\/extension-api\/host$/ }, () => ({
        path: join(root, "packages/extension-api/src/host.ts"),
      }));
      builder.onResolve({ filter: /^node:path$/ }, () => ({
        path: "path",
        namespace: "nerve",
      }));
      builder.onResolve({ filter: /^node-html-markdown$/ }, async () => {
        const directory = installed("node-html-markdown", "2.0.0");
        return { path: join(directory, "dist/index.js") };
      });
      builder.onLoad({ filter: /.*/, namespace: "nerve" }, (args) => ({
        // The runtime library provides the extension API, so that it and the extension
        // share one `ExtensionError`.
        contents:
          args.path === "extension-api"
            ? "module.exports = globalThis.__nerveExtensionApi;"
            : `export function extname(path) {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dot = name.lastIndexOf(".");
  return dot > 0 && name !== ".." ? name.slice(dot) : "";
}`,
        loader: "js",
      }));
    },
  };
}

async function bundle(entry, outfile, { extensionApi = false, banner } = {}) {
  await build({
    entryPoints: [entry],
    outfile,
    bundle: true,
    format: "iife",
    target: "es2020",
    charset: "utf8",
    legalComments: "none",
    logLevel: "warning",
    define: { "process.env.LOG_PERF": "undefined" },
    plugins: [modules(extensionApi)],
    ...(banner ? { banner: { js: banner } } : {}),
  });
}

/** `URL` and `URLSearchParams` as `quick_script` has them. */
function urlGlobals() {
  const head = readFileSync(join(here, "sandbox/runtime-head.js"), "utf8");
  const start = head.indexOf("  const formEncode = ");
  const end = "globalThis.URLSearchParams = URLSearchParams;";
  const stop = head.indexOf(end);
  if (start < 0 || stop < 0) throw new Error("The URL globals moved.");
  return `(() => {\n${head.slice(start, stop + end.length)}\n})();`;
}

await rm(assets, { recursive: true, force: true });
await mkdir(assets, { recursive: true });
const runtime = join(here, "runtime/sandbox-runtime");
await bundle(
  join(runtime, "extension-runtime.ts"),
  join(assets, "extension-runtime.js"),
  { extensionApi: true, banner: urlGlobals() },
);
await bundle(
  join(runtime, "credential-runtime.ts"),
  join(assets, "credential-runtime.js"),
  { extensionApi: true },
);

/** The plain data of a built bundle's definition, as the runtime library describes it. */
async function definitionOf(script) {
  const context = createContext({
    host: { call: async () => ({ ok: false }) },
    TextEncoder,
    TextDecoder,
    URL,
    URLSearchParams,
    atob,
    btoa,
    console,
  });
  runInContext(readFileSync(join(assets, "extension-runtime.js"), "utf8"), context);
  runInContext(script, context);
  context.payload = JSON.stringify({ op: "describe", token: "describe", models: {}, settings: {} });
  const reply = await runInContext(
    "__nerveExtensionInvoke(JSON.parse(payload), 1).then(JSON.stringify)",
    context,
  );
  const { ok, value, error } = JSON.parse(reply);
  if (!ok) throw new Error(error.message);
  return value;
}

/** In display order, as the old server registered them. */
const builtins = [
  "web-search",
  "atlassian",
  "diagram",
  "imagegen",
  "image-explanation",
];
for (const id of builtins) {
  const source = join(here, "extensions", id);
  const target = join(assets, "extensions", id);
  await bundle(join(source, "bundle.ts"), join(target, "bundle.js"));
  const definition = await definitionOf(
    readFileSync(join(target, "bundle.js"), "utf8"),
  );
  await writeFile(
    join(target, "definition.json"),
    `${JSON.stringify(definition)}\n`,
  );
  for (const name of ["docs", "icon.svg"])
    if (existsSync(join(source, name)))
      await cp(join(source, name), join(target, name), { recursive: true });
}
