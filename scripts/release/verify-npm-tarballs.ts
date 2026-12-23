#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  expectedNativePlatformPackages,
  nativeTarballFilename,
  type NativePlatformPackage,
} from "./native-prebuilds.ts";
import {
  electronBundle,
  gpuiBundle,
  webBundle,
  type DesktopBundle,
} from "./bundle-desktop.ts";
import {
  expectedGpuiPlatformPackages,
  gpuiAssetLicenses,
  gpuiTarballFilename,
  gpuiVersion,
  type BinaryPlatformPackage,
} from "./gpui-builds.ts";
import { webPlatformPackages } from "./web-builds.ts";
import { packTarballFilename } from "./release-artifacts.ts";
import {
  checkBundleImports,
  smokeBundledDaemon,
  smokeWebLauncher,
  smokeWorkerEntrypoints,
} from "./bundle-smoke.ts";
import { externalRuntimeDependencies } from "./npm-manifests.ts";
import { readJson } from "./workspace-packages.ts";
import { directInvocation } from "../cli/run.ts";
import { repoRoot, type PackageManifest } from "../workspace/repo.ts";

const publicPackage = ["@nervekit/desktop", "desktop"];

export async function verifyNpmTarballs(
  packDirectory = join(repoRoot, "release", "npm"),
) {
  const rootVersion = (await readJson("package.json")).version;
  const expectedFilename = `nervekit-desktop-${rootVersion}.tgz`;
  const tarball = join(packDirectory, expectedFilename);
  const manifest = extractJson(tarball, "package/package.json");
  if (manifest.name !== publicPackage[0] || manifest.version !== rootVersion)
    throw new Error(
      `${expectedFilename}: expected ${publicPackage[0]}@${rootVersion}, found ${manifest.name}@${manifest.version}.`,
    );
  if (manifest.private === true)
    throw new Error(
      `${expectedFilename}: public manifest must not be private.`,
    );
  if (JSON.stringify(manifest).includes("workspace:"))
    throw new Error(
      `${expectedFilename}: public manifest contains a workspace dependency.`,
    );

  const entries = tarEntries(tarball);
  const platformPackages = await expectedNativePlatformPackages();
  verifyPublicManifest(
    manifest,
    rootVersion,
    expectedFilename,
    platformPackages.map((platformPackage) => platformPackage.name),
  );
  verifyContents(entries, expectedFilename);
  verifyBin(tarball, expectedFilename);

  const platformTarballs = new Map<string, string>();
  for (const platformPackage of platformPackages) {
    const filename = nativeTarballFilename(platformPackage, rootVersion);
    const platformTarball = join(packDirectory, filename);
    verifyNativePlatformTarball(
      extractJson(platformTarball, "package/package.json"),
      tarEntries(platformTarball),
      platformPackage,
      rootVersion,
      filename,
    );
    platformTarballs.set(platformPackage.name, platformTarball);
  }
  await isolatedInstallSmoke({
    packageName: "desktop",
    tarball,
    version: rootVersion,
    runtimeVersion: rootVersion,
    platformTarballs,
    hostPackages: [`@nervekit/native-${hostTriple()}`],
    externals: externalRuntimeDependencies,
    helpIncludes: ["npx @nervekit/desktop@latest", "--connect <url>"],
  });
  console.log(
    `Verified ${publicPackage[0]}@${rootVersion}, ${platformPackages.length} native platform tarballs and isolated runtime resolution.`,
  );
  await verifyGpuiTarballs(packDirectory, rootVersion, platformTarballs);
  await verifyWebTarballs(packDirectory, rootVersion, platformTarballs);
}

/**
 * The GPUI track: `@nervekit/desktop@<version>-gpui` (no Electron) and the
 * six `@nervekit/gpui-<triple>` packages, installed beside the native ones.
 */
async function verifyGpuiTarballs(
  packDirectory: string,
  rootVersion: string,
  nativeTarballs: Map<string, string>,
) {
  const version = gpuiVersion(rootVersion);
  const filename = `nervekit-desktop-${version}.tgz`;
  const tarball = join(packDirectory, filename);
  const gpuiPackages = await expectedGpuiPlatformPackages();
  verifyGpuiDesktopManifest(
    extractJson(tarball, "package/package.json"),
    rootVersion,
    filename,
    [...nativeTarballs.keys()],
    gpuiPackages.map((gpuiPackage) => gpuiPackage.name),
  );
  verifyContents(tarEntries(tarball), filename, gpuiBundle);
  verifyBin(tarball, filename);

  const platformTarballs = new Map(nativeTarballs);
  for (const gpuiPackage of gpuiPackages) {
    const gpuiFilename = gpuiTarballFilename(gpuiPackage, rootVersion);
    const gpuiTarball = join(packDirectory, gpuiFilename);
    verifyBinaryPlatformTarball(
      gpuiTarball,
      gpuiPackage,
      version,
      gpuiFilename,
    );
    platformTarballs.set(gpuiPackage.name, gpuiTarball);
  }
  await isolatedInstallSmoke(
    {
      packageName: "desktop",
      tarball,
      version,
      runtimeVersion: rootVersion,
      platformTarballs,
      hostPackages: ["native", "gpui"].map(
        (prefix) => `@nervekit/${prefix}-${hostTriple()}`,
      ),
      externals: [],
      helpIncludes: ["npx @nervekit/desktop@next-gpui", "--attach"],
    },
    (directory) => {
      // Loads the host binary (and its shared libraries) without opening a window.
      const host = gpuiPackages.find(
        (gpuiPackage) => gpuiPackage.triple === hostTriple(),
      )!;
      const binary = join(
        directory,
        "node_modules",
        ...host.name.split("/"),
        host.binary,
      );
      if (!capture(binary, ["--help"], directory).includes("nerve-gpui"))
        throw new Error(
          `${host.name}: nerve-gpui --help output is incomplete.`,
        );
    },
  );
  console.log(
    `Verified @nervekit/desktop@${version}, ${gpuiPackages.length} GPUI platform tarballs and isolated runtime resolution.`,
  );
}

/** `@nervekit/web` and its platform packages; installed on Linux only. */
async function verifyWebTarballs(
  packDirectory: string,
  version: string,
  nativeTarballs: Map<string, string>,
) {
  const filename = packTarballFilename("@nervekit/web", version);
  const tarball = join(packDirectory, filename);
  const manifest = extractJson(tarball, "package/package.json");
  if (manifest.name !== "@nervekit/web" || manifest.version !== version)
    throw new Error(
      `${filename}: expected @nervekit/web@${version}, found ${manifest.name}@${manifest.version}.`,
    );
  const platformTarballs = new Map(
    [...nativeTarballs].filter(([name]) =>
      name.startsWith("@nervekit/native-linux-"),
    ),
  );
  for (const webPackage of webPlatformPackages) {
    const webFilename = packTarballFilename(webPackage.name, version);
    const webTarball = join(packDirectory, webFilename);
    verifyBinaryPlatformTarball(webTarball, webPackage, version, webFilename);
    platformTarballs.set(webPackage.name, webTarball);
  }
  const pinned = Object.entries(manifest.optionalDependencies ?? {});
  if (
    manifest.dependencies !== undefined ||
    pinned.length !== platformTarballs.size ||
    pinned.some(
      ([name, range]) => range !== version || !platformTarballs.has(name),
    )
  )
    throw new Error(
      `${filename}: must pin exactly ${[...platformTarballs.keys()].join(", ")} at ${version}.`,
    );
  verifyContents(tarEntries(tarball), filename, webBundle);
  verifyBin(tarball, filename);
  if (process.platform === "linux")
    await isolatedInstallSmoke(
      {
        packageName: "web",
        tarball,
        version,
        runtimeVersion: version,
        platformTarballs,
        hostPackages: [
          `@nervekit/native-${hostTriple()}`,
          `@nervekit/web-linux-${process.arch}`,
        ],
        externals: [],
        helpIncludes: ["npx @nervekit/web@latest", "--no-daemon", "pair"],
      },
      smokeWebLauncher,
    );
  console.log(
    `Verified @nervekit/web@${version} and ${webPlatformPackages.length} platform tarballs.`,
  );
}

export function verifyGpuiDesktopManifest(
  manifest: PackageManifest,
  rootVersion: string,
  filename: string,
  nativePackageNames: string[],
  gpuiPackageNames: string[],
) {
  const version = gpuiVersion(rootVersion);
  if (manifest.name !== publicPackage[0] || manifest.version !== version)
    throw new Error(
      `${filename}: expected ${publicPackage[0]}@${version}, found ${manifest.name}@${manifest.version}.`,
    );
  if (
    manifest.private === true ||
    JSON.stringify(manifest).includes("workspace:")
  )
    throw new Error(
      `${filename}: manifest must be public without workspace dependencies.`,
    );
  if (manifest.main !== undefined)
    throw new Error(`${filename}: the GPUI build has no Electron main entry.`);
  if (manifest.nerveVersion !== rootVersion)
    throw new Error(
      `${filename}: nerveVersion must be ${rootVersion}, the version the bundled daemon reports.`,
    );
  if (manifest.bin?.["nerve-desktop"] !== "./dist/bin.js")
    throw new Error(`${filename}: missing nerve-desktop bin entry.`);
  if (manifest.engines?.node !== ">=24.0.0")
    throw new Error(`${filename}: unexpected Node engine.`);
  if (manifest.dependencies !== undefined)
    throw new Error(`${filename}: the GPUI build must have no dependencies.`);
  const expectedOptional = Object.fromEntries(
    [
      ...nativePackageNames.map((name) => [name, rootVersion]),
      ...gpuiPackageNames.map((name) => [name, version]),
    ].sort(([left], [right]) => left!.localeCompare(right!)),
  );
  const actualOptional = Object.fromEntries(
    Object.entries(manifest.optionalDependencies ?? {}).sort(
      ([left], [right]) => left.localeCompare(right),
    ),
  );
  if (JSON.stringify(actualOptional) !== JSON.stringify(expectedOptional))
    throw new Error(
      `${filename}: optionalDependencies must pin exactly ${JSON.stringify(expectedOptional)}.`,
    );
}

function verifyBinaryPlatformTarball(
  tarball: string,
  gpuiPackage: BinaryPlatformPackage,
  version: string,
  filename: string,
) {
  const manifest = extractJson(tarball, "package/package.json");
  if (manifest.name !== gpuiPackage.name || manifest.version !== version)
    throw new Error(
      `${filename}: expected ${gpuiPackage.name}@${version}, found ${manifest.name}@${manifest.version}.`,
    );
  const expectedFields: [string, unknown, unknown][] = [
    ["os", manifest.os, [gpuiPackage.os]],
    ["cpu", manifest.cpu, [gpuiPackage.cpu]],
    ["libc", manifest.libc, gpuiPackage.libc],
  ];
  for (const [field, actual, expected] of expectedFields)
    if (JSON.stringify(actual) !== JSON.stringify(expected))
      throw new Error(
        `${filename}: expected ${field} ${JSON.stringify(expected)}, found ${JSON.stringify(actual)}.`,
      );
  if (manifest.dependencies || manifest.optionalDependencies)
    throw new Error(`${filename}: platform package must have no dependencies.`);
  const expected = [
    "package/package.json",
    "package/LICENSE",
    "package/NOTICE",
    `package/${gpuiPackage.binary}`,
    ...gpuiAssetLicenses.map((path) => `package/licenses/${basename(path)}`),
  ].sort();
  const actual = tarEntries(tarball)
    .filter((entry) => entry !== "package" && entry !== "package/licenses")
    .sort();
  if (JSON.stringify(actual) !== JSON.stringify(expected))
    throw new Error(
      `${filename}: expected exactly ${expected.join(", ")}, found ${actual.join(", ")}.`,
    );
  if (gpuiPackage.os !== "win32" && process.platform !== "win32") {
    const line = capture("tar", ["-tvzf", tarball])
      .split(/\r?\n/)
      .find((entry) => entry.trim().endsWith(`package/${gpuiPackage.binary}`));
    if (!line || !/^-rwx/.test(line.trim()))
      throw new Error(`${filename}: ${gpuiPackage.binary} is not executable.`);
  }
}

/** Checks one `@nervekit/native-<triple>` tarball: manifest metadata and exact contents. */
export function verifyNativePlatformTarball(
  manifest: PackageManifest,
  entries: string[],
  platformPackage: NativePlatformPackage,
  version: string,
  filename: string,
) {
  if (manifest.name !== platformPackage.name || manifest.version !== version)
    throw new Error(
      `${filename}: expected ${platformPackage.name}@${version}, found ${manifest.name}@${manifest.version}.`,
    );
  if (manifest.private === true)
    throw new Error(`${filename}: manifest must not be private.`);
  if (JSON.stringify(manifest).includes("workspace:"))
    throw new Error(`${filename}: manifest contains a workspace dependency.`);
  if (manifest.main !== platformPackage.filename)
    throw new Error(`${filename}: main must be ${platformPackage.filename}.`);
  const expectedFields: [string, unknown, unknown][] = [
    ["os", manifest.os, [platformPackage.os]],
    ["cpu", manifest.cpu, [platformPackage.cpu]],
    ["libc", manifest.libc, platformPackage.libc],
  ];
  for (const [field, actual, expected] of expectedFields)
    if (JSON.stringify(actual) !== JSON.stringify(expected))
      throw new Error(
        `${filename}: expected ${field} ${JSON.stringify(expected)}, found ${JSON.stringify(actual)}.`,
      );
  const publishConfig = manifest.publishConfig as
    | { access?: string }
    | undefined;
  if (publishConfig?.access !== "public")
    throw new Error(`${filename}: publishConfig.access must be public.`);
  const repository = manifest.repository as { url?: string } | undefined;
  if (!repository?.url)
    throw new Error(`${filename}: repository.url is required for provenance.`);
  if (manifest.dependencies || manifest.optionalDependencies)
    throw new Error(`${filename}: platform package must have no dependencies.`);

  const expected = [
    "package/package.json",
    "package/LICENSE",
    "package/NOTICE",
    `package/${platformPackage.filename}`,
  ].sort();
  const actual = entries.filter((entry) => entry !== "package").sort();
  if (JSON.stringify(actual) !== JSON.stringify(expected))
    throw new Error(
      `${filename}: expected exactly ${expected.join(", ")}, found ${actual.join(", ")}.`,
    );
}

export function verifyPublicManifest(
  manifest: PackageManifest,
  version: string,
  filename: string,
  nativePackageNames: string[] = [],
) {
  if (manifest.main !== "dist/main.js")
    throw new Error(`${filename}: unexpected main entry ${manifest.main}.`);
  if (manifest.bin?.["nerve-desktop"] !== "./dist/bin.js")
    throw new Error(`${filename}: missing nerve-desktop bin entry.`);
  if (manifest.engines?.node !== ">=24.0.0")
    throw new Error(`${filename}: unexpected Node engine.`);
  if (manifest.repository?.directory !== "packages/desktop-shell")
    throw new Error(`${filename}: unexpected repository directory.`);

  if (manifest.bundleDependencies !== undefined)
    throw new Error(`${filename}: bundleDependencies must not be set.`);
  const dependencyNames = Object.keys(manifest.dependencies ?? {}).sort();
  const expectedDependencies = [...externalRuntimeDependencies].sort();
  if (JSON.stringify(dependencyNames) !== JSON.stringify(expectedDependencies))
    throw new Error(
      `${filename}: dependencies must be exactly the external packages ${expectedDependencies.join(", ")}, found ${dependencyNames.join(", ")}.`,
    );
  const expectedNative = Object.fromEntries(
    [...nativePackageNames].sort().map((name) => [name, version]),
  );
  if (
    JSON.stringify(manifest.optionalDependencies ?? {}) !==
    JSON.stringify(expectedNative)
  )
    throw new Error(
      `${filename}: optionalDependencies must pin exactly ${JSON.stringify(expectedNative)}.`,
    );
  for (const name of nativePackageNames)
    if (manifest.dependencies?.[name] !== undefined)
      throw new Error(`${filename}: ${name} must be optional, not required.`);
}

/** Files npm adds or the package ships at the root, besides dist/ and build/. */
const rootFiles = new Set([
  "package/package.json",
  "package/README.md",
  "package/LICENSE",
  "package/NOTICE",
  "package/THIRD-PARTY-LICENSES.txt",
]);

/** Paths that must never ship: source maps, declarations, build info, unbundled deps. */
export const forbiddenTarballPath =
  /(?:^|\/)(?:src|test|tests|\.nerve|\.git|release|coverage|cache|node_modules)(?:\/|$)|\.(?:log|sqlite|db|node|map|tsbuildinfo)$|\.d\.[cm]?ts$/i;

/** The configure-nerve skill ships the extension API declarations as reference for the agent. */
const skillDeclarationReference =
  /^package\/dist\/builtin\/configure-nerve\/reference\/extensions\/api\/[^]*\.d\.ts$/;

function forbiddenEntry(entry: string): boolean {
  if (!forbiddenTarballPath.test(entry)) return false;
  return !(
    skillDeclarationReference.test(entry) &&
    !forbiddenTarballPath.test(entry.replace(/\.d\.ts$/, ".ts"))
  );
}

export function verifyContents(
  entries: string[],
  filename: string,
  bundle: DesktopBundle = electronBundle,
) {
  for (const entry of bundle.outputFiles.map((file) => `package/${file}`))
    requireEntry(entries, entry, filename);
  const directories = [
    "dist",
    ...bundle.assets
      .map(([, destination]) => destination.split("/")[0]!)
      .filter((directory) => directory !== "dist"),
  ].map((directory) => `package/${directory}`);
  for (const entry of entries) {
    if (
      entry === "package" ||
      rootFiles.has(entry) ||
      directories.some(
        (directory) => entry === directory || entry.startsWith(`${directory}/`),
      )
    ) {
      if (forbiddenEntry(entry))
        throw new Error(`${filename}: forbidden packed path ${entry}.`);
      continue;
    }
    throw new Error(`${filename}: unexpected packed path ${entry}.`);
  }
  if (
    bundle.outputFiles.includes("dist/web/index.html") &&
    !entries.some((entry) => entry.startsWith("package/dist/web/assets/"))
  )
    throw new Error(`${filename}: bundled workbench web assets are missing.`);
  if (!entries.some((entry) => entry.endsWith(".LEGAL.txt")))
    throw new Error(`${filename}: linked legal comments were not packed.`);
}

function verifyBin(tarball: string, filename: string) {
  const source = capture("tar", ["-xOzf", tarball, "package/dist/bin.js"]);
  if (!source.startsWith("#!/usr/bin/env node"))
    throw new Error(`${filename}: desktop bin is missing its Node shebang.`);
  // Windows filesystems do not expose Unix executable bits, so npm cannot
  // preserve one in tarballs packed there. The published tarball is built on
  // Linux, where this check still protects the installed CLI.
  if (process.platform !== "win32") {
    const verbose = capture("tar", ["-tvzf", tarball]);
    const line = verbose
      .split(/\r?\n/)
      .find((entry) => entry.trim().endsWith("package/dist/bin.js"));
    if (!line || !/^-rwx/.test(line.trim()))
      throw new Error(`${filename}: desktop bin is not executable.`);
  }
}

interface InstallSmoke {
  /** Name without the scope: `desktop` or `web`. */
  packageName: string;
  tarball: string;
  /** Version the launcher reports (`<version>-gpui` for the GPUI build). */
  version: string;
  /** Version the bundled daemon reports: the release version. */
  runtimeVersion: string;
  /** Platform package name -> tarball, installed through `overrides`. */
  platformTarballs: Map<string, string>;
  /** The only platform packages this machine should install. */
  hostPackages: string[];
  externals: readonly string[];
  helpIncludes: string[];
}

async function isolatedInstallSmoke(
  smoke: InstallSmoke,
  afterInstall?: (directory: string) => void | Promise<void>,
) {
  const { tarball, version, platformTarballs } = smoke;
  const directory = await mkdtemp(join(os.tmpdir(), "nerve-npm-smoke-"));
  try {
    await writeFile(
      join(directory, "package.json"),
      `${JSON.stringify({ name: "nerve-release-smoke", version: "1.0.0", private: true, type: "module", overrides: Object.fromEntries([...platformTarballs].map(([name, path]) => [name, `file:${path}`])) }, null, 2)}\n`,
    );
    run(
      "npm",
      ["install", "--ignore-scripts", "--no-audit", "--no-fund", tarball],
      directory,
    );

    const lock = JSON.parse(
      await readFile(join(directory, "package-lock.json"), "utf8"),
    );
    if (JSON.stringify(lock).includes("workspace:"))
      throw new Error("isolated package-lock contains workspace references.");
    // Only the host's platform packages may be installed (os/cpu/libc filtering).
    const installed = [...platformTarballs.keys()]
      .filter((name) =>
        existsSync(join(directory, "node_modules", ...name.split("/"))),
      )
      .sort();
    const hostPackages = [...smoke.hostPackages].sort();
    if (JSON.stringify(installed) !== JSON.stringify(hostPackages))
      throw new Error(
        `expected only ${hostPackages.join(", ")} to be installed, found ${installed.join(", ") || "none"}.`,
      );

    const scoped = (
      await readdir(join(directory, "node_modules", "@nervekit"))
    ).sort();
    const expectedScoped = [
      smoke.packageName,
      ...hostPackages.map((name) => name.slice("@nervekit/".length)),
    ].sort();
    if (JSON.stringify(scoped) !== JSON.stringify(expectedScoped))
      throw new Error(
        `expected only ${expectedScoped.join(", ")} under node_modules/@nervekit, found ${scoped.join(", ")}.`,
      );

    const packageRoot = join(
      directory,
      "node_modules",
      "@nervekit",
      smoke.packageName,
    );
    await checkBundleImports(packageRoot, smoke.externals);
    await smokeBundledDaemon(packageRoot, smoke.runtimeVersion);
    await smokeWorkerEntrypoints(packageRoot);

    const bin = join(packageRoot, "dist", "bin.js");
    const versionOutput = capture(
      process.execPath,
      [bin, "--version"],
      directory,
    ).trim();
    if (versionOutput !== `@nervekit/${smoke.packageName} ${version}`)
      throw new Error(
        `${smoke.packageName} --version returned ${JSON.stringify(versionOutput)}.`,
      );
    const helpOutput = capture(process.execPath, [bin, "--help"], directory);
    if (
      !helpOutput.includes("Usage:") ||
      smoke.helpIncludes.some((text) => !helpOutput.includes(text))
    )
      throw new Error(`${tarball}: --help output is incomplete.`);
    await afterInstall?.(directory);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
}

function hostTriple() {
  if (process.platform === "win32") return `win32-${process.arch}-msvc`;
  if (process.platform === "darwin") return `darwin-${process.arch}`;
  return `${process.platform}-${process.arch}-gnu`;
}

export function requireEntry(
  entries: string[],
  entry: string,
  filename: string,
) {
  if (!entries.includes(entry))
    throw new Error(`${filename}: missing ${entry}.`);
}

function extractJson(tarball: string, entry: string) {
  return JSON.parse(capture("tar", ["-xOzf", tarball, entry]));
}

function tarEntries(tarball: string) {
  return capture("tar", ["-tzf", tarball])
    .split(/\r?\n/)
    .filter(Boolean)
    .map((entry) => entry.replace(/\/$/, ""));
}

function capture(command: string, args: string[], cwd = repoRoot) {
  const invocation = directInvocation(command, args);
  const result = spawnSync(invocation.command, invocation.args, {
    cwd,
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(
      `${command} ${args.join(" ")} failed (${result.status}): ${result.stderr || result.stdout}`,
    );
  return result.stdout;
}

function run(command: string, args: string[], cwd = repoRoot) {
  const invocation = directInvocation(command, args);
  const result = spawnSync(invocation.command, invocation.args, {
    cwd,
    stdio: "inherit",
  });
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(
      `${command} ${args.join(" ")} failed with exit code ${result.status}.`,
    );
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  await verifyNpmTarballs(
    process.argv[2] ? resolve(process.argv[2]) : undefined,
  );
}
