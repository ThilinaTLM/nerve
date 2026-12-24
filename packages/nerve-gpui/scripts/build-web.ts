// Builds the browser client into a directory `nerve-web-serve` can serve or
// embed. `pnpm gpui:web-serve` runs this file and builds the self-contained
// program around the release build (`--npm`: the two Linux ones for npm). The first run installs the `wasm-bindgen`
// tool the build needs into `target/web-tools`.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFile,
  mkdir,
  readdir,
  readFile,
  rm,
  writeFile,
} from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { brotliCompress, constants } from "node:zlib";
import { CliError, defineCli } from "../../../scripts/cli/main.ts";
import { runCommand } from "../../../scripts/development/owned-processes.ts";
import {
  webBinariesDirectory,
  webPlatformPackages,
} from "../../../scripts/release/web-builds.ts";

/** The repository root: the Cargo workspace and its `target/`. */
const REPO = fileURLToPath(new URL("../../..", import.meta.url));
const TARGET = "wasm32-unknown-unknown";

/** The tool must match the library version in Cargo.lock exactly. */
async function wasmBindgen(repo: string): Promise<string> {
  const lock = await readFile(join(repo, "Cargo.lock"), "utf8");
  const version = /name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)?.[1];
  if (!version) throw new Error("Cargo.lock has no wasm-bindgen.");
  const root = join(repo, "target", "web-tools");
  const tool = join(root, "bin", "wasm-bindgen");
  let installed = "";
  try {
    installed = execFileSync(tool, ["--version"], { encoding: "utf8" });
  } catch {
    // Not installed yet.
  }
  if (installed.trim().split(" ")[1] !== version) {
    console.log(`[nerve] Installing wasm-bindgen ${version} (once)`);
    await runCommand(
      "cargo",
      [
        "install",
        "wasm-bindgen-cli",
        "--version",
        version,
        "--locked",
        "--root",
        root,
      ],
      { cwd: repo, env: process.env },
    );
  }
  return tool;
}

/** The app's icons, as the Svelte client has them. */
const ICONS = join(REPO, "assets", "web-icons");
const INSTALL_FILES = [
  "apple-touch-icon.png",
  "pwa-192x192.png",
  "pwa-512x512.png",
  "pwa-maskable-512x512.png",
];

/** The app's font in the weights `index.html` uses. */
const FONTS = join(REPO, "assets", "fonts");
const PAGE_FONTS = ["Outfit-Regular.ttf", "Outfit-Medium.ttf"];

/** Every `text` in the page replaced; the page must have it. */
function fillIn(html: string, text: string, value: string): string {
  if (!html.includes(text)) throw new Error(`index.html has no ${text}.`);
  return html.replaceAll(text, value);
}

/**
 * Returns the build's directory: `index.html` and what installing the page
 * needs, and everything else in a directory named after its contents, so
 * browsers can keep those files.
 */
export async function buildWeb(
  profile: "release" | "web-dev",
  env: NodeJS.ProcessEnv,
): Promise<string> {
  const options = { cwd: REPO, env };
  await runCommand("rustup", ["target", "add", TARGET], options);
  await runCommand(
    "cargo",
    ["build", "-p", "nerve-web", "--target", TARGET, "--profile", profile],
    options,
  );
  const out = join(REPO, "target", "web", profile);
  const generated = join(out, "generated");
  const dist = join(out, "dist");
  await rm(out, { recursive: true, force: true });
  await mkdir(generated, { recursive: true });
  await runCommand(
    await wasmBindgen(REPO),
    [
      "--target",
      "web",
      "--no-typescript",
      // Function names are a fifth of the module; `web-dev` keeps them for
      // readable stack traces.
      ...(profile === "release" ? ["--remove-name-section"] : []),
      "--out-dir",
      generated,
      join(REPO, "target", TARGET, profile, "nerve_web.wasm"),
    ],
    options,
  );

  const page = join(REPO, "crates", "nerve-web");
  const files = new Map<string, Buffer>();
  files.set("boot.js", await readFile(join(page, "boot.js")));
  for (const name of PAGE_FONTS) {
    files.set(name, await readFile(join(FONTS, name)));
  }
  for (const name of (await readdir(generated)).sort()) {
    files.set(name, await readFile(join(generated, name)));
  }
  const hash = createHash("sha256");
  for (const [name, bytes] of files) hash.update(name).update(bytes);
  const version = hash.digest("hex").slice(0, 16);
  await mkdir(join(dist, version), { recursive: true });
  for (const [name, bytes] of files) {
    const path = join(dist, version, name);
    if (profile === "release") {
      await writeFile(`${path}.br`, await compress(bytes));
    } else {
      await writeFile(path, bytes);
    }
  }
  const wasm = files.get("nerve_web_bg.wasm");
  if (!wasm) throw new Error("wasm-bindgen wrote no nerve_web_bg.wasm.");
  let html = await readFile(join(page, "index.html"), "utf8");
  for (const name of ["boot.js", ...PAGE_FONTS]) {
    html = fillIn(html, `"./${name}"`, `"./${version}/${name}"`);
  }
  // Browsers count a download unpacked, whatever its `Content-Length` says.
  html = fillIn(html, 'data-bytes="0"', `data-bytes="${wasm.length}"`);
  await writeFile(join(dist, "index.html"), html);
  const manifest = "manifest.webmanifest";
  await copyFile(join(page, manifest), join(dist, manifest));
  for (const name of INSTALL_FILES) {
    await copyFile(join(ICONS, name), join(dist, name));
  }
  return dist;
}

function compress(bytes: Buffer): Promise<Buffer> {
  return promisify(brotliCompress)(bytes, {
    params: {
      [constants.BROTLI_PARAM_QUALITY]: 11,
      [constants.BROTLI_PARAM_LGWIN]: constants.BROTLI_MAX_WINDOW_BITS,
      [constants.BROTLI_PARAM_SIZE_HINT]: bytes.length,
    },
  });
}

/** `--npm`: the static builds `@nervekit/web` ships, for both architectures. */
async function buildForNpm(env: NodeJS.ProcessEnv): Promise<void> {
  await rm(webBinariesDirectory, { recursive: true, force: true });
  await mkdir(webBinariesDirectory, { recursive: true });
  for (const { rustTarget, artifact, binary } of webPlatformPackages) {
    await runCommand("rustup", ["target", "add", rustTarget], {
      cwd: REPO,
      env,
    });
    const variable = rustTarget.toUpperCase().replaceAll("-", "_");
    await runCommand("cargo", [...BUILD_SERVE, "--target", rustTarget], {
      cwd: REPO,
      // Rust brings its own linker and C library for these.
      env: { ...env, [`CARGO_TARGET_${variable}_LINKER`]: "rust-lld" },
    });
    await copyFile(
      join(REPO, "target", rustTarget, "release", binary),
      join(webBinariesDirectory, artifact),
    );
  }
  console.log(`[nerve] Built the npm programs in ${webBinariesDirectory}`);
}

const BUILD_SERVE = ["build", "--locked", "--release", "-p", "nerve-web-serve"];

await defineCli(import.meta.url, async (args) => {
  try {
    const dist = await buildWeb("release", process.env);
    const env = { ...process.env, NERVE_WEB_DIST: dist };
    if (args.includes("--npm")) return await buildForNpm(env);
    await runCommand("cargo", BUILD_SERVE, { cwd: REPO, env });
    console.log(
      `[nerve] Built ${join(REPO, "target", "release", "nerve-web-serve")}`,
    );
  } catch (error) {
    throw new CliError(`[nerve] ${(error as Error).message}`, {
      cause: error,
    });
  }
});
