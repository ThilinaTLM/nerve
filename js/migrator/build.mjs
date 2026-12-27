// Builds the frozen migrator: `node build.mjs --reference <worktree> [--out <dir>]`.
//
// The reference is a checkout of the TypeScript server, already built; it is only read.
// Rebuild `dist/` only when a released migration step is fixed there.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const root = dirname(fileURLToPath(import.meta.url));
const { values } = parseArgs({
  options: { reference: { type: "string" }, out: { type: "string" } },
});
if (!values.reference)
  throw new Error("Usage: node build.mjs --reference <worktree> [--out <dir>]");
const reference = resolve(values.reference);
const out = resolve(values.out ?? join(root, "dist"));
const run = (command, args) =>
  execFileSync(command, args, { cwd: reference, encoding: "utf8" });

// The released step folders must match their lock.
run(join(reference, "node_modules/.bin/tsx"), [
  "scripts/storage-migrations/check.ts",
]);
if (run("git", ["status", "--porcelain", "--untracked-files=no"]).trim())
  throw new Error("The reference has uncommitted changes.");
const commit = run("git", ["rev-parse", "HEAD"]).trim();

const requireReference = createRequire(join(reference, "package.json"));
const esbuild = requireReference("esbuild");
const server = join(reference, "packages/workbench-server");
const native = await import(
  pathToFileURL(join(reference, "packages/native/dist/index.js")).href
);

// No released step spawns through the native layer. The two queries answer "nothing";
// everything else fails loudly.
const nativeStub = [
  "const refuse = (name) => () => {",
  "  throw new Error(`The migrator has no native layer: ${name}`);",
  "};",
  "const namespace = (name) =>",
  "  new Proxy({}, { get: (_, key) => refuse(`${name}.${String(key)}`) });",
  ...Object.entries(native).map(([name, value]) => {
    const stub =
      name === "managedProcessForChild" || name === "managedProcessEnforcement"
        ? "() => undefined"
        : typeof value === "function"
          ? `refuse(${JSON.stringify(name)})`
          : `namespace(${JSON.stringify(name)})`;
    return `export const ${name} = ${stub};`;
  }),
].join("\n");

const plugin = {
  name: "migrator",
  setup(build) {
    build.onResolve({ filter: /^reference:/ }, ({ path }) => ({
      path: join(server, "dist", path.slice("reference:".length)),
    }));
    build.onResolve({ filter: /^@nervekit\/native$/ }, () => ({
      path: "native-stub",
      namespace: "native-stub",
    }));
    build.onLoad({ filter: /.*/, namespace: "native-stub" }, () => ({
      contents: nativeStub,
    }));
  },
};

mkdirSync(out, { recursive: true });
await esbuild.build({
  // Paths in the output are relative to the reference, wherever it is.
  absWorkingDir: reference,
  stdin: {
    contents: readFileSync(join(root, "entry.ts"), "utf8"),
    resolveDir: reference,
    sourcefile: "entry.ts",
    loader: "ts",
  },
  outfile: join(out, "main.js"),
  bundle: true,
  format: "esm",
  platform: "node",
  target: "node24",
  // Identifiers stay readable: stacks go into failure reports.
  minify: false,
  banner: {
    js: 'import { createRequire as __migratorCreateRequire } from "node:module";\nconst require = __migratorCreateRequire(import.meta.url);',
  },
  legalComments: "linked",
  logLevel: "warning",
  plugins: [plugin],
});

const main = readFileSync(join(out, "main.js"));
writeFileSync(join(out, "package.json"), '{ "type": "module" }\n');
writeFileSync(
  join(out, "main.js.sha256"),
  `${createHash("sha256").update(main).digest("hex")}  main.js\n`,
);

const { MIGRATION_METADATA } = await import(
  pathToFileURL(
    join(
      server,
      "dist/infrastructure/migrations/framework/registry-metadata.js",
    ),
  ).href
);
const json = (path, value) =>
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
if (!values.out) {
  json(join(root, "migrations.lock.json"), MIGRATION_METADATA);
  json(join(root, "source.json"), {
    reference: commit,
    esbuild: esbuild.version,
    target: "node24",
  });
}
console.log(`${join(out, "main.js")}: ${main.length} bytes from ${commit}`);
