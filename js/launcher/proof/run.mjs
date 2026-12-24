// Throwaway proof (package 12.14): the launcher and a platform package install
// from a registry and start a native binary through `npx` on this system.
// The registry is served from tarballs on this machine; nothing is published.
// Needs Node 24, npm and rustc. Usage: node js/launcher/proof/run.mjs
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { platformBinaries } from "../platform.js";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const launcher = dirname(here);
const version = "0.0.0-proof";
const windows = process.platform === "win32";
const work = mkdtempSync(join(tmpdir(), "nerve-npx-proof-"));
const entries = process.platform === "linux" ? ["desktop", "web"] : ["desktop"];

const native = join(work, windows ? "proof.exe" : "proof");
await run("rustc", ["--edition", "2021", join(here, "proof.rs"), "-o", native]);

// The platform packages, laid out as `xtask pack` will lay them out.
const packages = new Map();
for (const entry of entries) {
  const found = platformBinaries(entry, process.platform, process.arch);
  assert.ok(found, `no platform packages for ${process.platform}`);
  for (const { name, binary } of [found.server, found.client])
    packages.set(name, { binary });
}
for (const [name, { binary }] of packages) {
  const folder = join(work, basename(name));
  mkdirSync(folder);
  copyFileSync(native, join(folder, binary));
  if (!windows) chmodSync(join(folder, binary), 0o755);
  packages.set(name, {
    folder,
    manifest: {
      name,
      version,
      os: [process.platform],
      cpu: [process.arch],
      ...(process.platform === "linux" ? { libc: ["glibc"] } : {}),
      files: [binary],
    },
  });
}
// A package of another platform, which npm has to leave out.
const other = "@nervekit/server-proof-other";
mkdirSync(join(work, "other"));
packages.set(other, {
  folder: join(work, "other"),
  manifest: { name: other, version, os: ["aix"] },
});
const optional = Object.fromEntries(
  [...packages.keys()].map((name) => [name, version]),
);
for (const entry of entries) {
  const name = `@nervekit/${entry}`;
  const folder = join(work, entry);
  mkdirSync(folder);
  for (const file of ["launch.js", "platform.js", `${entry}.js`])
    copyFileSync(join(launcher, file), join(folder, file));
  packages.set(name, {
    folder,
    manifest: {
      name,
      version,
      type: "module",
      bin: { [`nerve-${entry}`]: `${entry}.js` },
      optionalDependencies: optional,
    },
  });
}

// npm and npx are scripts on Windows, so run their entry point with Node.
const npmRoot = (
  await run("npm", ["root", "--global"], { shell: windows })
).stdout.trim();
const cli = (name) => join(npmRoot, "npm", "bin", `${name}-cli.js`);

for (const [name, item] of packages) {
  writeFileSync(
    join(item.folder, "package.json"),
    JSON.stringify(item.manifest),
  );
  const { stdout } = await run(
    process.execPath,
    [cli("npm"), "pack", "--json", "--pack-destination", work],
    { cwd: item.folder },
  );
  const [{ filename }] = JSON.parse(stdout);
  item.tarball = readFileSync(join(work, filename.replaceAll("/", "-")));
  assert.ok(item.tarball.length, name);
}

let origin;
const registry = createServer((request, response) => {
  const path = decodeURIComponent(request.url.split("?")[0]).slice(1);
  const tarball = packages.get(path.replace(/^tarball\//, ""));
  if (path.startsWith("tarball/") && tarball) {
    response.end(tarball.tarball);
    return;
  }
  const item = packages.get(path);
  if (!item) {
    response.writeHead(404).end("{}");
    return;
  }
  const digest = createHash("sha512").update(item.tarball).digest("base64");
  response.setHeader("content-type", "application/json");
  response.end(
    JSON.stringify({
      name: path,
      "dist-tags": { latest: version },
      versions: {
        [version]: {
          ...item.manifest,
          dist: {
            tarball: `${origin}/tarball/${path}`,
            integrity: `sha512-${digest}`,
          },
        },
      },
    }),
  );
});
await new Promise((resolve) => registry.listen(0, "127.0.0.1", resolve));
origin = `http://127.0.0.1:${registry.address().port}`;

const config = join(work, "npmrc");
writeFileSync(config, `registry=${origin}/\n@nervekit:registry=${origin}/\n`);
const env = {
  ...process.env,
  npm_config_userconfig: config,
  npm_config_cache: join(work, "cache"),
  NO_PROXY: "127.0.0.1",
  no_proxy: "127.0.0.1",
};

try {
  for (const entry of entries) {
    const result = await run(
      process.execPath,
      [cli("npx"), "--yes", `@nervekit/${entry}@${version}`, "--home", "a b"],
      { cwd: work, env, timeout: 120_000 },
    ).then(
      () => assert.fail("the binary exits with 7"),
      (error) => error,
    );
    assert.equal(result.code, 7, result.stderr);
    const lines = result.stdout.trim().split(/\r?\n/);
    const expected =
      entry === "desktop"
        ? ["program=nerve-gpui", "argument=--server", /nerve-server(\.exe)?$/]
        : [
            "program=nerve-server",
            "argument=web",
            "argument=--web-serve",
            /nerve-web-serve$/,
          ];
    for (const [index, line] of expected.entries())
      if (line instanceof RegExp) assert.match(lines[index], line);
      else assert.equal(lines[index], line);
    assert.deepEqual(lines.slice(expected.length, -1), [
      "argument=--home",
      "argument=a b",
    ]);
    assert.match(lines.at(-1), /^node=.*node(\.exe)?$/);
    console.log(
      `ok: npx @nervekit/${entry} (${process.platform}-${process.arch})`,
    );
  }
} finally {
  registry.close();
  rmSync(work, { recursive: true, force: true });
}
