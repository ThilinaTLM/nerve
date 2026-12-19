import { readFileSync } from "node:fs";
import { join } from "node:path";
import { findPackageRoot } from "../infrastructure/package-root.js";

export const version = readPackageVersion();

function readPackageVersion(): string {
  const packageJsonPath = join(
    findPackageRoot(import.meta.url),
    "package.json",
  );

  try {
    return packageVersion(JSON.parse(readFileSync(packageJsonPath, "utf8")));
  } catch {
    return "0.0.0-dev";
  }
}

/**
 * The Nerve release version of a package manifest. The GPUI build is
 * published as `<version>-gpui`; its manifest's `nerveVersion` holds the
 * release version, which extension compatibility compares against.
 */
function packageVersion(manifest: {
  version?: unknown;
  nerveVersion?: unknown;
}): string {
  for (const value of [manifest.nerveVersion, manifest.version])
    if (typeof value === "string" && value.length > 0) return value;
  return "0.0.0-dev";
}
