#!/usr/bin/env node
// The npm tarballs of a release: what Release: Cut attaches to the draft
// GitHub release, what Release: Publish uploads to npm and what Release:
// Promote moves between dist-tags. Runs under plain Node (no pnpm install).
//
// Two tracks: `release` (thirteen packages, `next` then `latest`) and `gpui` (the
// experimental GPUI build, seven `<version>-gpui` packages, published on
// `next-gpui` by staging publishes only).
//
//   node scripts/release/release-artifacts.ts checksums <dir> <version>
//   node scripts/release/release-artifacts.ts verify <dir> <version>
//   node scripts/release/release-artifacts.ts list <version> [release|gpui]
//     prints "<name> <version> <tarball> <track>" per package
//   node scripts/release/release-artifacts.ts dist-tag <version> <tag> <current>
//     prints the tag to publish under, so that a tag never moves back
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import {
  expectedNativePlatformPackages,
  nativeTarballFilename,
} from "./native-prebuilds.ts";
import {
  expectedGpuiPlatformPackages,
  gpuiTarballFilename,
  gpuiVersion,
} from "./gpui-builds.ts";
import { webPlatformPackages } from "./web-builds.ts";
import { CliError, defineCli } from "../cli/main.ts";

export const CHECKSUMS_FILE = "SHA256SUMS";

/** Extension packages in publish order: the SDK pins the other two at the exact version. */
const extensionPackages = [
  "@nervekit/extension-api",
  "@nervekit/ui-kit",
  "@nervekit/extension-sdk",
];

export type ReleaseTrack = "release" | "gpui";

export interface ReleasePackage {
  name: string;
  version: string;
  tarball: string;
  track: ReleaseTrack;
}

/**
 * The dist-tag to publish `version` under: `tag`, unless that would move it back
 * from `current` (a fix on an older line). Then `staging-X.Y` or `stable-X.Y`
 * (`next-gpui-X.Y` for the GPUI track); Promote moves `latest` back on purpose.
 */
export function publishDistTag(version: string, tag: string, current: string) {
  const numbers = (value: string) => {
    const match = /^(\d+)\.(\d+)\.(\d+)/.exec(value);
    if (!match) throw new Error(`Not a version: ${value}`);
    return match.slice(1).map(Number);
  };
  if (!current) return tag;
  const next = numbers(version);
  const now = numbers(current);
  const index = next.findIndex((part, i) => part !== now[i]);
  if (index < 0 || next[index]! > now[index]!) return tag;
  const channels: Record<string, string> = {
    next: "staging",
    latest: "stable",
  };
  return `${channels[tag] ?? tag}-${next[0]}.${next[1]}`;
}

/** `npm pack`/`pnpm pack` filename: scope without `@`, `/` replaced by `-`. */
export function packTarballFilename(name: string, version: string) {
  return `${name.replace(/^@/, "").replace("/", "-")}-${version}.tgz`;
}

/**
 * Every release package in publish order: the platform packages, then
 * `@nervekit/desktop` (pins them as optionalDependencies), then
 * `@nervekit/web` after its own platform packages, then the GPUI
 * track (its platform packages, then its desktop build), then the extension
 * packages.
 */
export async function releasePackages(
  version: string,
  rootDirectory?: string,
): Promise<ReleasePackage[]> {
  const platformPackages = await expectedNativePlatformPackages(rootDirectory);
  const gpuiPackages = await expectedGpuiPlatformPackages(rootDirectory);
  const gpui = gpuiVersion(version);
  const release = (name: string, tarball: string): ReleasePackage => ({
    name,
    version,
    tarball,
    track: "release",
  });
  return [
    ...platformPackages.map((platformPackage) =>
      release(
        platformPackage.name,
        nativeTarballFilename(platformPackage, version),
      ),
    ),
    release(
      "@nervekit/desktop",
      packTarballFilename("@nervekit/desktop", version),
    ),
    ...[...webPlatformPackages.map((entry) => entry.name), "@nervekit/web"].map(
      (name) => release(name, packTarballFilename(name, version)),
    ),
    ...gpuiPackages.map((gpuiPackage) => ({
      name: gpuiPackage.name,
      version: gpui,
      tarball: gpuiTarballFilename(gpuiPackage, version),
      track: "gpui" as const,
    })),
    {
      name: "@nervekit/desktop",
      version: gpui,
      tarball: packTarballFilename("@nervekit/desktop", gpui),
      track: "gpui",
    },
    ...extensionPackages.map((name) =>
      release(name, packTarballFilename(name, version)),
    ),
  ];
}

function sha256(contents: Buffer) {
  return createHash("sha256").update(contents).digest("hex");
}

/** `sha256sum` format, sorted by filename. */
export function formatChecksums(sums: Map<string, string>) {
  return [...sums]
    .sort(([left], [right]) => left.localeCompare(right))
    .map(([file, hash]) => `${hash}  ${file}\n`)
    .join("");
}

export function parseChecksums(source: string) {
  const sums = new Map<string, string>();
  for (const line of source.split("\n")) {
    if (!line.trim()) continue;
    const match = /^([0-9a-f]{64}) [ *](\S+)$/.exec(line);
    if (!match || sums.has(match[2]!))
      throw new Error(`Malformed ${CHECKSUMS_FILE} line: ${line}`);
    sums.set(match[2]!, match[1]!);
  }
  return sums;
}

/** Fails unless `actual` holds exactly the expected tarballs (plus SHA256SUMS when required). */
export function assertInventory(
  actual: string[],
  expected: string[],
  { withChecksums }: { withChecksums: boolean },
) {
  const want = [...expected, ...(withChecksums ? [CHECKSUMS_FILE] : [])].sort();
  const have = [...actual].sort();
  const missing = want.filter((file) => !have.includes(file));
  const extra = have.filter((file) => !want.includes(file));
  if (missing.length || extra.length)
    throw new Error(
      `Release artifacts do not match.${missing.length ? `\nMissing: ${missing.join(", ")}` : ""}${extra.length ? `\nUnexpected: ${extra.join(", ")}` : ""}`,
    );
}

function tarballManifest(path: string) {
  const result = spawnSync("tar", ["-xOzf", path, "package/package.json"], {
    encoding: "utf8",
  });
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(
      `Could not read package.json from ${path}: ${result.stderr}`,
    );
  return JSON.parse(result.stdout) as { name?: string; version?: string };
}

/** Write SHA256SUMS for the release tarballs; fails on a missing or unexpected file. */
export async function writeChecksums(directory: string, version: string) {
  const packages = await releasePackages(version);
  const files = (await readdir(directory)).filter((f) => f !== CHECKSUMS_FILE);
  assertInventory(
    files,
    packages.map((entry) => entry.tarball),
    { withChecksums: false },
  );
  const sums = new Map<string, string>();
  for (const file of files)
    sums.set(file, sha256(await readFile(join(directory, file))));
  await writeFile(join(directory, CHECKSUMS_FILE), formatChecksums(sums));
}

/**
 * Check a downloaded release: exactly the release tarballs and SHA256SUMS, every
 * checksum matches, and every tarball holds the expected package and version.
 */
export async function verifyReleaseArtifacts(
  directory: string,
  version: string,
) {
  const packages = await releasePackages(version);
  const tarballs = packages.map((entry) => entry.tarball);
  assertInventory(await readdir(directory), tarballs, { withChecksums: true });
  const sums = parseChecksums(
    await readFile(join(directory, CHECKSUMS_FILE), "utf8"),
  );
  assertInventory([...sums.keys()], tarballs, { withChecksums: false });
  for (const { name, version: expected, tarball } of packages) {
    const path = join(directory, tarball);
    if (sha256(await readFile(path)) !== sums.get(tarball))
      throw new Error(`${tarball} does not match ${CHECKSUMS_FILE}.`);
    const manifest = tarballManifest(path);
    if (manifest.name !== name || manifest.version !== expected)
      throw new Error(
        `${tarball}: expected ${name}@${expected}, found ${manifest.name}@${manifest.version}.`,
      );
  }
  return packages;
}

const usage =
  "Usage: release-artifacts.ts checksums <dir> <version> | verify <dir> <version> | list <version> [release|gpui] | dist-tag <version> <tag> <current>";

await defineCli(import.meta.url, async ([command, ...args]) => {
  if (command === "checksums" && args.length === 2) {
    await writeChecksums(args[0]!, args[1]!);
    console.log(`Wrote ${CHECKSUMS_FILE} for ${args[1]} in ${args[0]}.`);
  } else if (command === "verify" && args.length === 2) {
    const packages = await verifyReleaseArtifacts(args[0]!, args[1]!);
    console.log(
      `Verified ${packages.length} release tarballs for ${args[1]} against ${CHECKSUMS_FILE}.`,
    );
  } else if (command === "dist-tag" && args.length === 3) {
    console.log(publishDistTag(args[0]!, args[1]!, args[2]!));
  } else if (
    command === "list" &&
    (args.length === 1 ||
      (args.length === 2 && (args[1] === "release" || args[1] === "gpui")))
  ) {
    for (const entry of await releasePackages(args[0]!))
      if (!args[1] || entry.track === args[1])
        console.log(
          `${entry.name} ${entry.version} ${entry.tarball} ${entry.track}`,
        );
  } else throw new CliError(usage);
});
