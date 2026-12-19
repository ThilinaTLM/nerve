#!/usr/bin/env node
// The experimental GPUI desktop track: `@nervekit/desktop@<version>-gpui`
// (no Electron) plus one `@nervekit/gpui-<triple>` package per native target,
// each holding a single `nerve-gpui` binary. Staging publishes put them on the
// `next-gpui` dist-tag; stable publishes and promotion leave them alone.
//
//   node scripts/release/gpui-builds.ts collect <rust-target> <binary> <out-dir>
import { copyFile, mkdir, readdir } from "node:fs/promises";
import { join } from "node:path";
import {
  expectedNativePlatformPackages,
  nativePrebuildFilename,
} from "./native-prebuilds.ts";
import { CliError, defineCli } from "../cli/main.ts";
import { repoRoot } from "../workspace/repo.ts";

/** Where Release: Cut collects the six `nerve-gpui.<triple>[.exe]` builds. */
export const gpuiBinariesDirectory = join(repoRoot, "release", "gpui-bins");

/** License texts of assets compiled into the binary (fonts, icons). */
export const gpuiAssetLicenses = [
  "packages/desktop-gpui/assets/fonts/Outfit-LICENSE.txt",
  "packages/desktop-gpui/assets/icons/LICENSE-lucide.txt",
];

/** Version of every package on the GPUI track. */
export function gpuiVersion(version: string) {
  return `${version}-gpui`;
}

export interface GpuiPlatformPackage {
  /** napi platform triple, e.g. `linux-x64-gnu`. */
  triple: string;
  /** Published npm name, e.g. `@nervekit/gpui-linux-x64-gnu`. */
  name: string;
  /** Binary filename inside the package. */
  binary: string;
  /** Build filename in {@link gpuiBinariesDirectory}, e.g. `nerve-gpui.linux-x64-gnu`. */
  artifact: string;
  os: string;
  cpu: string;
  libc?: string[];
}

function gpuiPlatformPackage(native: {
  triple: string;
  os: string;
  cpu: string;
  libc?: string[];
}): GpuiPlatformPackage {
  const exe = native.os === "win32" ? ".exe" : "";
  return {
    triple: native.triple,
    name: `@nervekit/gpui-${native.triple}`,
    binary: `nerve-gpui${exe}`,
    artifact: `nerve-gpui.${native.triple}${exe}`,
    os: native.os,
    cpu: native.cpu,
    ...(native.libc ? { libc: native.libc } : {}),
  };
}

/** One GPUI package per native target, sorted by triple. */
export async function expectedGpuiPlatformPackages(rootDirectory = repoRoot) {
  return (await expectedNativePlatformPackages(rootDirectory)).map(
    gpuiPlatformPackage,
  );
}

export function gpuiTarballFilename(
  platformPackage: GpuiPlatformPackage,
  version: string,
) {
  return `nervekit-gpui-${platformPackage.triple}-${gpuiVersion(version)}.tgz`;
}

/** Fails unless `directory` holds exactly the six GPUI builds. */
export async function verifyGpuiBinaries(
  directory = gpuiBinariesDirectory,
  rootDirectory = repoRoot,
) {
  const packages = await expectedGpuiPlatformPackages(rootDirectory);
  const expected = packages.map((entry) => entry.artifact).sort();
  const actual = (await readdir(directory).catch(() => [])).sort();
  if (JSON.stringify(actual) !== JSON.stringify(expected))
    throw new Error(
      `GPUI build inventory in ${directory} must contain exactly:\n${expected.map((name) => `  ${name}`).join("\n")}\nFound:\n${actual.map((name) => `  ${name}`).join("\n") || "  (empty)"}`,
    );
  return packages;
}

/** Manifest for one `@nervekit/gpui-<triple>` package. */
export function gpuiPlatformManifest(
  platformPackage: GpuiPlatformPackage,
  rootManifest: { author?: unknown; license?: unknown },
  version: string,
) {
  return {
    name: platformPackage.name,
    version: gpuiVersion(version),
    description: `Nerve's experimental native (GPUI) desktop client for ${platformPackage.triple}.`,
    author: rootManifest.author,
    license: rootManifest.license,
    os: [platformPackage.os],
    cpu: [platformPackage.cpu],
    ...(platformPackage.libc ? { libc: platformPackage.libc } : {}),
    files: [platformPackage.binary, "LICENSE", "NOTICE", "licenses/**"],
    publishConfig: {
      access: "public",
      registry: "https://registry.npmjs.org",
    },
    repository: {
      type: "git",
      url: "git+https://github.com/ThilinaTLM/nerve.git",
      directory: "packages/desktop-gpui",
    },
    homepage: "https://github.com/ThilinaTLM/nerve#readme",
  };
}

const usage = "Usage: gpui-builds.ts collect <rust-target> <binary> <out-dir>";

await defineCli(import.meta.url, async ([command, ...args]) => {
  if (command !== "collect" || args.length !== 3) throw new CliError(usage);
  const [target, binary, outDirectory] = args as [string, string, string];
  // Same target -> triple mapping as the native prebuilds.
  const triple = nativePrebuildFilename(target).replace(
    /^nerve_native\.(.+)\.node$/,
    "$1",
  );
  const artifact = `nerve-gpui.${triple}${target.includes("windows") ? ".exe" : ""}`;
  await mkdir(outDirectory, { recursive: true });
  await copyFile(binary, join(outDirectory, artifact));
  console.log(`Collected ${binary} as ${join(outDirectory, artifact)}.`);
});
