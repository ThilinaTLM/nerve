// End to end, as an author would get it: pack extension-api and the SDK, install the tarballs
// with npm, scaffold an `integration` extension with `nerve-ext init`, run `nerve-ext check`, and
// compare dist/ with the fixture the server's tests load.
//   pnpm --filter @nervekit/extension-sdk e2e
// Needs network for the third-party dependencies (esbuild, vitest ...). Not a unit test:
// a cold install takes a minute or more. Set KEEP=1 to keep the temporary folder.
// Set NERVE_SDK_TARBALLS=<dir> to test already packed tarballs (Release: Cut tests the ones it
// publishes) instead of packing them here.
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import {
  mkdtemp,
  mkdir,
  readdir,
  readFile,
  rm,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { fixtureDist, fixtureId } from "./fixture.ts";

const packages = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const root = await mkdtemp(join(tmpdir(), "nerve-sdk-e2e-"));

function run(command: string, args: string[], cwd: string): string {
  console.log(`$ ${command} ${args.join(" ")}  (${cwd})`);
  return execFileSync(command, args, {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "inherit"],
  });
}

try {
  // 1. Tarballs.
  const packed = process.env.NERVE_SDK_TARBALLS;
  const tarballs = packed ? resolve(packed) : join(root, "tarballs");
  if (!packed) {
    await mkdir(tarballs);
    for (const name of ["extension-api", "extension-sdk"])
      run(
        "pnpm",
        ["pack", "--pack-destination", tarballs],
        join(packages, name),
      );
  }
  const files = (await readdir(tarballs)).map((file) => join(tarballs, file));
  assert.equal(
    files.length,
    2,
    `expected two tarballs, got ${files.join(", ")}`,
  );

  // 2. Scaffold with the packed SDK.
  const tools = join(root, "tools");
  await mkdir(tools);
  await writeFile(
    join(tools, "package.json"),
    '{"name":"tools","private":true}\n',
  );
  run(
    "npm",
    ["install", "--ignore-scripts", "--no-audit", "--no-fund", ...files],
    tools,
  );
  const workspace = join(root, "workspace");
  await mkdir(workspace);
  const bin = join(tools, "node_modules", ".bin", "nerve-ext");
  run(bin, ["init", fixtureId, "--kind", "integration"], workspace);
  const project = join(workspace, fixtureId);

  // 3. Install the project from the same tarballs (the pinned version is not on npm yet).
  run(
    "npm",
    ["install", "--ignore-scripts", "--no-audit", "--no-fund", ...files],
    project,
  );
  const pkg = JSON.parse(await readFile(join(project, "package.json"), "utf8"));
  assert.match(
    pkg.dependencies["@nervekit/extension-sdk"],
    /^(\d+\.\d+\.\d+|file:.*)$/,
  );

  // 4. check = tsc + build + validate + vitest.
  console.log(run("npx", ["nerve-ext", "check"], project));

  // 5. The output is what the server's installed-extension tests load.
  const dist = join(project, "dist");
  assert.equal(
    await readFile(join(dist, "backend.js"), "utf8"),
    await readFile(join(fixtureDist, "backend.js"), "utf8"),
  );
  const built = JSON.parse(await readFile(join(dist, "manifest.json"), "utf8"));
  const committed = JSON.parse(
    await readFile(join(fixtureDist, "manifest.json"), "utf8"),
  );
  delete built.sdkVersion;
  delete committed.sdkVersion;
  assert.deepEqual(built, committed);
  console.log("e2e passed");
} finally {
  if (process.env.KEEP) console.log(`kept ${root}`);
  else await rm(root, { recursive: true, force: true });
}
