/**
 * The `@nervekit/gpui-<triple>` package holding this platform's `nerve-gpui`
 * binary. Triples match the `@nervekit/native-<triple>` packages; undefined on
 * a platform without a GPUI build.
 */
export function gpuiPlatformPackage(
  platform: NodeJS.Platform,
  arch: string,
): { name: string; binary: string } | undefined {
  if (arch !== "x64" && arch !== "arm64") return undefined;
  const triple = {
    linux: `linux-${arch}-gnu`,
    darwin: `darwin-${arch}`,
    win32: `win32-${arch}-msvc`,
  }[platform as string];
  if (!triple) return undefined;
  return {
    name: `@nervekit/gpui-${triple}`,
    binary: platform === "win32" ? "nerve-gpui.exe" : "nerve-gpui",
  };
}
