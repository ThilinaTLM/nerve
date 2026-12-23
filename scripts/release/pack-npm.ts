import { spawnSync } from "node:child_process";
import {
  access,
  chmod,
  cp,
  mkdir,
  readdir,
  rm,
  writeFile,
} from "node:fs/promises";
import { basename, join } from "node:path";
import {
  nativePlatformPackage,
  nativeTarballFilename,
  verifyNativePrebuilds,
  type NativePlatformPackage,
} from "./native-prebuilds.ts";
import {
  assertWorkspaceVersionsMatch,
  bundledPackages as internalPackages,
  readJson,
} from "./workspace-packages.ts";
import { directInvocation } from "../cli/run.ts";
import { repoRoot } from "../workspace/repo.ts";
import {
  collectDistributionDependencies,
  nativeOptionalDependencies,
  nativePlatformManifest,
} from "./npm-manifests.ts";
import {
  bundleDesktop,
  electronBundle,
  gpuiBundle,
  webBundle,
  type DesktopBundle,
} from "./bundle-desktop.ts";
import {
  binaryPlatformManifest,
  expectedGpuiPlatformPackages,
  gpuiAssetLicenses,
  gpuiBinariesDirectory,
  gpuiTarballFilename,
  gpuiVersion,
  verifyBinaries,
  type BinaryPlatformPackage,
} from "./gpui-builds.ts";
import { webBinariesDirectory, webPlatformPackages } from "./web-builds.ts";
import { packTarballFilename } from "./release-artifacts.ts";
import { verifyNpmTarballs } from "./verify-npm-tarballs.ts";

const releaseRoot = join(repoRoot, "release");
const packDir = join(releaseRoot, "npm");
const stageRoot = join(releaseRoot, "npm-stage", "desktop");
const gpuiStageRoot = join(releaseRoot, "npm-stage", "nerve-gpui");
const webStageRoot = join(releaseRoot, "npm-stage", "nerve-web");

try {
  await verifyBuildOutputs();
  await rm(packDir, { recursive: true, force: true });
  await rm(join(releaseRoot, "npm-stage"), { recursive: true, force: true });
  await mkdir(packDir, { recursive: true });
  const platformPackages = await stageNativePlatformPackages();
  const rootVersion = (await readJson("package.json")).version;
  const gpuiPackages = await expectedGpuiPlatformPackages();
  await stageBinaryPackages(
    gpuiPackages,
    gpuiBinariesDirectory,
    gpuiVersion(rootVersion),
    "Nerve's experimental native (GPUI) desktop client",
  );
  await stageBinaryPackages(
    webPlatformPackages,
    webBinariesDirectory,
    rootVersion,
    "Nerve's browser client and its web server",
  );
  await stageDesktopDistribution(platformPackages);
  await stageGpuiDesktopDistribution(platformPackages, gpuiPackages);
  await stageWebDistribution(platformPackages);

  for (const platformPackage of platformPackages) {
    console.log(`Packing ${platformPackage.name}...`);
    run(
      "npm",
      ["pack", "--pack-destination", packDir],
      nativeStageRoot(platformPackage),
    );
  }
  for (const binaryPackage of [...gpuiPackages, ...webPlatformPackages]) {
    console.log(`Packing ${binaryPackage.name}...`);
    run(
      "npm",
      ["pack", "--pack-destination", packDir],
      binaryStageRoot(binaryPackage),
    );
  }
  console.log("Packing @nervekit/desktop...");
  run("npm", ["pack", "--pack-destination", packDir], stageRoot);
  console.log(`Packing @nervekit/desktop@${gpuiVersion(rootVersion)}...`);
  run("npm", ["pack", "--pack-destination", packDir], gpuiStageRoot);
  console.log("Packing @nervekit/web...");
  run("npm", ["pack", "--pack-destination", packDir], webStageRoot);

  const expectedFilenames = [
    `nervekit-desktop-${rootVersion}.tgz`,
    `nervekit-desktop-${gpuiVersion(rootVersion)}.tgz`,
    ...["@nervekit/web", ...webPlatformPackages.map((entry) => entry.name)].map(
      (name) => packTarballFilename(name, rootVersion),
    ),
    ...platformPackages.map((platformPackage) =>
      nativeTarballFilename(platformPackage, rootVersion),
    ),
    ...gpuiPackages.map((gpuiPackage) =>
      gpuiTarballFilename(gpuiPackage, rootVersion),
    ),
  ].sort();
  const packed = (await readdir(packDir))
    .filter((name) => name.endsWith(".tgz"))
    .sort();
  if (JSON.stringify(packed) !== JSON.stringify(expectedFilenames)) {
    throw new Error(
      `Expected exactly ${expectedFilenames.join(", ")}, but found ${packed.join(", ") || "no tarballs"}.`,
    );
  }

  for (const name of packed) console.log(`Packed ${join(packDir, name)}.`);
  await verifyNpmTarballs(packDir);
} finally {
  await rm(join(releaseRoot, "npm-stage"), {
    recursive: true,
    force: true,
  });
}

async function verifyBuildOutputs() {
  const required = [
    ...[electronBundle, gpuiBundle, webBundle].flatMap((bundle) => [
      ...Object.values(bundle.entryPoints),
      ...bundle.assets.map(([source]) => source),
    ]),
    "packages/workbench-app/dist/index.html",
  ];
  for (const relativePath of required) {
    await access(join(repoRoot, relativePath)).catch(() => {
      throw new Error(
        `Missing ${relativePath}. Run pnpm build before packing the desktop package.`,
      );
    });
  }
}

function nativeStageRoot(platformPackage: NativePlatformPackage) {
  return join(releaseRoot, "npm-stage", `native-${platformPackage.triple}`);
}

/** Stages one `@nervekit/native-<triple>` package per prebuilt binary. */
async function stageNativePlatformPackages() {
  await assertWorkspaceVersionsMatch();
  const prebuilds = join(repoRoot, "packages", "native", "prebuilds");
  const filenames = await verifyNativePrebuilds(prebuilds);
  const platformPackages = filenames.map(nativePlatformPackage);
  const rootManifest = await readJson("package.json");
  const nativeManifest = await readJson(
    join("packages", "native", "package.json"),
  );
  for (const platformPackage of platformPackages) {
    const root = nativeStageRoot(platformPackage);
    await mkdir(root, { recursive: true });
    await cp(
      join(prebuilds, platformPackage.filename),
      join(root, platformPackage.filename),
    );
    for (const filename of ["LICENSE", "NOTICE"]) {
      await cp(join(repoRoot, filename), join(root, filename));
    }
    await writeJson(
      join(root, "package.json"),
      nativePlatformManifest(
        platformPackage,
        nativeManifest,
        rootManifest.version,
      ),
    );
  }
  return platformPackages;
}

function binaryStageRoot(binaryPackage: BinaryPlatformPackage) {
  return join(
    releaseRoot,
    "npm-stage",
    binaryPackage.name.slice("@nervekit/".length),
  );
}

/** Stages one package per Rust build in `directory`. */
async function stageBinaryPackages(
  packages: BinaryPlatformPackage[],
  directory: string,
  version: string,
  description: string,
) {
  await verifyBinaries(directory, packages);
  const rootManifest = await readJson("package.json");
  for (const binaryPackage of packages) {
    const root = binaryStageRoot(binaryPackage);
    await mkdir(join(root, "licenses"), { recursive: true });
    const binary = join(root, binaryPackage.binary);
    await cp(join(directory, binaryPackage.artifact), binary);
    await chmod(binary, 0o755);
    for (const filename of ["LICENSE", "NOTICE"])
      await cp(join(repoRoot, filename), join(root, filename));
    for (const license of gpuiAssetLicenses)
      await cp(
        join(repoRoot, license),
        join(root, "licenses", basename(license)),
      );
    await writeJson(
      join(root, "package.json"),
      binaryPlatformManifest(
        binaryPackage,
        rootManifest,
        version,
        `${description} for ${binaryPackage.triple}.`,
      ),
    );
  }
}

/** Copies the bundle, root files and an executable `dist/bin.js` into `root`. */
async function stageBundle(root: string, bundle: DesktopBundle) {
  await mkdir(root, { recursive: true });
  await bundleDesktop({ repoRoot, stageRoot: root, bundle });
  for (const filename of ["LICENSE", "NOTICE", "README.md"]) {
    await cp(join(repoRoot, filename), join(root, filename));
  }
  await chmod(join(root, "dist", "bin.js"), 0o755);
}

/**
 * `@nervekit/desktop@<version>-gpui`: the launcher of the native client and
 * the bundled daemon, without Electron. Pins the native and GPUI platform
 * packages exactly.
 */
async function stageGpuiDesktopDistribution(
  platformPackages: NativePlatformPackage[],
  gpuiPackages: BinaryPlatformPackage[],
) {
  const rootManifest = await readJson("package.json");
  const desktopManifest = await readJson(
    join("packages", "desktop-shell", "package.json"),
  );
  await stageBundle(gpuiStageRoot, gpuiBundle);
  const version = rootManifest.version;
  await writeJson(join(gpuiStageRoot, "package.json"), {
    name: "@nervekit/desktop",
    version: gpuiVersion(version),
    // The release version the bundled daemon reports (`app/version.ts`).
    nerveVersion: version,
    description:
      "UI-first personal AI coding harness: experimental native desktop client (GPUI, no Electron).",
    author: desktopManifest.author,
    license: desktopManifest.license,
    type: desktopManifest.type,
    publishConfig: {
      access: "public",
      registry: "https://registry.npmjs.org",
    },
    repository: desktopManifest.repository,
    homepage: desktopManifest.homepage,
    bin: desktopManifest.bin,
    files: [
      "dist/**",
      "README.md",
      "THIRD-PARTY-LICENSES.txt",
      "LICENSE",
      "NOTICE",
    ],
    optionalDependencies: {
      ...nativeOptionalDependencies(platformPackages, version),
      ...Object.fromEntries(
        gpuiPackages.map((gpuiPackage) => [
          gpuiPackage.name,
          gpuiVersion(version),
        ]),
      ),
    },
    engines: desktopManifest.engines,
  });
}

/** `@nervekit/web`: the launcher and the bundled server, for Linux. */
async function stageWebDistribution(platformPackages: NativePlatformPackage[]) {
  const { version } = await readJson("package.json");
  const serverManifest = await readJson(
    join("packages", "workbench-server", "package.json"),
  );
  await stageBundle(webStageRoot, webBundle);
  await writeJson(join(webStageRoot, "package.json"), {
    name: "@nervekit/web",
    version,
    description:
      "UI-first personal AI coding harness for a Linux server, used from the browser.",
    author: serverManifest.author,
    license: serverManifest.license,
    type: serverManifest.type,
    publishConfig: {
      access: "public",
      registry: "https://registry.npmjs.org",
    },
    repository: serverManifest.repository,
    homepage: serverManifest.homepage,
    bin: { "nerve-web": "./dist/bin.js" },
    files: [
      "dist/**",
      "README.md",
      "THIRD-PARTY-LICENSES.txt",
      "LICENSE",
      "NOTICE",
    ],
    optionalDependencies: {
      ...nativeOptionalDependencies(
        platformPackages.filter((entry) => entry.os === "linux"),
        version,
      ),
      ...Object.fromEntries(
        webPlatformPackages.map((entry) => [entry.name, version]),
      ),
    },
    engines: { node: ">=24.0.0" },
  });
}

async function stageDesktopDistribution(
  platformPackages: NativePlatformPackage[],
) {
  const rootManifest = await readJson("package.json");
  const desktopManifest = await readJson(
    join("packages", "desktop-shell", "package.json"),
  );
  const internalManifests = new Map();
  for (const [name, directory] of internalPackages) {
    const manifest = await readJson(
      join("packages", directory, "package.json"),
    );
    if (manifest.name !== name)
      throw new Error(
        `packages/${directory}/package.json is ${manifest.name}, expected ${name}.`,
      );
    internalManifests.set(name, manifest);
  }

  await stageBundle(stageRoot, electronBundle);

  const dependencies = collectDistributionDependencies(
    desktopManifest,
    internalManifests.values(),
  );
  const publicManifest = {
    name: "@nervekit/desktop",
    version: rootManifest.version,
    description: "UI-first personal AI coding harness desktop application.",
    author: desktopManifest.author,
    license: desktopManifest.license,
    type: desktopManifest.type,
    publishConfig: {
      access: "public",
      registry: "https://registry.npmjs.org",
    },
    repository: desktopManifest.repository,
    homepage: desktopManifest.homepage,
    desktopName: desktopManifest.desktopName,
    main: desktopManifest.main,
    bin: desktopManifest.bin,
    files: [
      "dist/**",
      "build/**",
      "README.md",
      "THIRD-PARTY-LICENSES.txt",
      "LICENSE",
      "NOTICE",
    ],
    dependencies,
    optionalDependencies: nativeOptionalDependencies(
      platformPackages,
      rootManifest.version,
    ),
    engines: desktopManifest.engines,
  };
  await writeJson(join(stageRoot, "package.json"), publicManifest);
}

async function writeJson(path: string, value: unknown) {
  await writeFile(path, `${JSON.stringify(value, null, 2)}\n`);
}

function run(command: string, args: string[], cwd: string) {
  const invocation = directInvocation(command, args);
  const result = spawnSync(invocation.command, invocation.args, {
    cwd,
    stdio: "inherit",
    env: process.env,
  });
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(
      `${command} ${args.join(" ")} failed in ${cwd} with exit code ${result.status}.`,
    );
}
