// The platform packages a launcher needs. `xtask pack` copies these files into
// the published `@nervekit/desktop`, `@nervekit/server` and `@nervekit/web`.
import { join } from "node:path";

const triples = {
  linux: { x64: "linux-x64-gnu", arm64: "linux-arm64-gnu" },
  darwin: { x64: "darwin-x64", arm64: "darwin-arm64" },
  win32: { x64: "win32-x64-msvc", arm64: "win32-arm64-msvc" },
};

/**
 * The packages and binaries of `entry` (`desktop`, `server` or `web`) on a
 * platform, or undefined when it does not run there. `server` has no client.
 */
export function platformBinaries(entry, platform, arch) {
  const triple = Object.hasOwn(triples, platform)
    ? triples[platform][arch]
    : undefined;
  if (!triple || (entry === "web" && platform !== "linux")) return undefined;
  const exe = platform === "win32" ? ".exe" : "";
  const server = {
    name: `@nervekit/server-${triple}`,
    binary: join(`nerve-server${exe}`),
  };
  if (entry === "server") return { server };
  const client =
    entry === "web"
      ? { name: `@nervekit/web-linux-${arch}`, binary: "nerve-web-serve" }
      : { name: `@nervekit/gpui-${triple}`, binary: `nerve-gpui${exe}` };
  return { server, client };
}
