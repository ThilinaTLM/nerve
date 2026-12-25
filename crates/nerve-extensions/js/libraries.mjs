// node crates/nerve-extensions/js/libraries.mjs <out>
// Copies the libraries a `quick_script` can use, with their licenses, into the server's
// sandbox assets. `xtask js build` runs it; `pnpm install` has to have run.
import { cp, mkdir } from "node:fs/promises";
import { readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../../..");
// The package that depends on them; they move with it when `packages/` goes.
const modules = join(root, "packages/tools/node_modules");

const libraries = [
  { name: "xlsx", file: "dist/xlsx.full.min.js" },
  { name: "papaparse", file: "papaparse.min.js" },
  // Shipped unminified by the package, so it gets one esbuild pass.
  { name: "docx", file: "dist/index.iife.js", out: "docx.min.js", minify: true },
  { name: "mammoth", file: "mammoth.browser.min.js" },
  // The bundle build includes JSZip (the min build does not); it defines both globals.
  { name: "pptxgenjs", file: "dist/pptxgen.bundle.js" },
  { name: "jszip", file: "dist/jszip.min.js", license: "LICENSE.markdown" },
];

function esbuild() {
  const store = join(root, "node_modules/.pnpm");
  const found = readdirSync(store).find((entry) => entry === "esbuild@0.28.1");
  if (!found) throw new Error("esbuild@0.28.1 is not installed.");
  return createRequire(join(root, "package.json"))(
    join(store, found, "node_modules/esbuild"),
  );
}

const [out] = process.argv.slice(2);
if (!out) throw new Error("usage: libraries.mjs <out>");
const destination = resolve(out);
await mkdir(destination, { recursive: true });
for (const { name, file, ...options } of libraries) {
  const source = join(modules, name);
  const target = join(destination, options.out ?? file.split("/").pop());
  if (options.minify)
    await esbuild().build({
      entryPoints: [join(source, file)],
      outfile: target,
      minify: true,
      target: "es2020",
      legalComments: "none",
      logLevel: "warning",
    });
  else await cp(join(source, file), target);
  await cp(
    join(source, options.license ?? "LICENSE"),
    join(destination, `${name}.LICENSE`),
  );
}
