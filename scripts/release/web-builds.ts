// The platform packages of `@nervekit/web`: one `@nervekit/web-linux-<arch>`
// each, holding a static `nerve-web-serve` with the browser client embedded.
// Linux only: it is meant for servers. Part of the `release` track.
import { join } from "node:path";
import type { BinaryPlatformPackage } from "./gpui-builds.ts";
import { repoRoot } from "../workspace/repo.ts";

/** Where `pnpm gpui:web-serve --npm` puts the builds. */
export const webBinariesDirectory = join(repoRoot, "release", "web-bins");

export const webPlatformPackages: (BinaryPlatformPackage & {
  rustTarget: string;
})[] = [
  ["arm64", "aarch64"],
  ["x64", "x86_64"],
].map(([cpu, machine]) => ({
  triple: `linux-${cpu}`,
  name: `@nervekit/web-linux-${cpu}`,
  binary: "nerve-web-serve",
  artifact: `nerve-web-serve.linux-${cpu}`,
  os: "linux",
  cpu: cpu!,
  // Static, so it runs whatever the distribution's C library is.
  rustTarget: `${machine}-unknown-linux-musl`,
}));
