import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { gpuiPlatformPackage } from "../src/gpui/platform.ts";

describe("GPUI platform package", () => {
  it("matches the native package triples", () => {
    assert.deepEqual(gpuiPlatformPackage("linux", "x64"), {
      name: "@nervekit/gpui-linux-x64-gnu",
      binary: "nerve-gpui",
    });
    assert.deepEqual(gpuiPlatformPackage("darwin", "arm64"), {
      name: "@nervekit/gpui-darwin-arm64",
      binary: "nerve-gpui",
    });
    assert.deepEqual(gpuiPlatformPackage("win32", "arm64"), {
      name: "@nervekit/gpui-win32-arm64-msvc",
      binary: "nerve-gpui.exe",
    });
  });

  it("has no package for other platforms", () => {
    assert.equal(gpuiPlatformPackage("freebsd", "x64"), undefined);
    assert.equal(gpuiPlatformPackage("linux", "ia32"), undefined);
  });
});
