import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { EventEmitter } from "node:events";
import { join } from "node:path";
import test from "node:test";
import { ensureExecutable, forward, information, plan } from "../launch.js";
import { platformBinaries } from "../platform.js";

const base = {
  name: "@nervekit/desktop",
  args: ["--home", "/h"],
  env: { PATH: "/p", NERVE_DESKTOP_DEV_SLOT: "3", NERVE_ASSETS_DIR: "/a" },
  resolve: (name) => `/pkg/${name.split("/")[1]}`,
  platform: "linux",
  arch: "x64",
  glibc: true,
  executable: () => {},
};

test("every released platform resolves; others do not", () => {
  for (const platform of ["linux", "darwin", "win32"])
    for (const arch of ["x64", "arm64"]) {
      assert.ok(platformBinaries("desktop", platform, arch));
      assert.ok(platformBinaries("server", platform, arch));
    }
  assert.equal(platformBinaries("web", "darwin", "arm64"), undefined);
  assert.equal(platformBinaries("desktop", "linux", "ia32"), undefined);
  assert.equal(platformBinaries("desktop", "freebsd", "x64"), undefined);
  assert.equal(
    platformBinaries("desktop", "win32", "x64").client.binary,
    "nerve-gpui.exe",
  );
});

test("desktop passes the server to the client, web runs the server", () => {
  const desktop = plan({ ...base, entry: "desktop" });
  assert.equal(desktop.program, join("/pkg/gpui-linux-x64-gnu/nerve-gpui"));
  assert.deepEqual(desktop.args, [
    "--server",
    join("/pkg/server-linux-x64-gnu/nerve-server"),
    "--home",
    "/h",
  ]);
  assert.deepEqual(desktop.env, { PATH: "/p", NERVE_NODE: process.execPath });

  const web = plan({ ...base, entry: "web", args: ["pair"] });
  assert.equal(web.program, join("/pkg/server-linux-x64-gnu/nerve-server"));
  assert.deepEqual(web.args, [
    "web",
    "--web-serve",
    join("/pkg/web-linux-x64/nerve-web-serve"),
    "pair",
  ]);
});

test("server runs the server alone, on the home it is given", () => {
  const server = plan({ ...base, entry: "server" });
  assert.equal(server.program, join("/pkg/server-linux-x64-gnu/nerve-server"));
  assert.deepEqual(server.args, ["--home", "/h"]);
  assert.equal(server.env.NERVE_HOME, "/h");

  const inline = plan({ ...base, entry: "server", args: ["--home=/i"] });
  assert.equal(inline.env.NERVE_HOME, "/i");
  assert.throws(
    () => plan({ ...base, entry: "server", args: ["--home"] }),
    /--home needs a directory/,
  );
  assert.deepEqual(plan({ ...base, entry: "server", args: ["pair"] }).args, [
    "pair",
  ]);
});

test("a missing package, musl and another platform each say what to do", () => {
  const missing = () => {
    throw new Error("not found");
  };
  assert.throws(
    () => plan({ ...base, entry: "desktop", resolve: missing }),
    /server-linux-x64-gnu is not installed.*reinstall @nervekit\/desktop/,
  );
  assert.throws(
    () => plan({ ...base, entry: "desktop", glibc: false }),
    /musl/,
  );
  assert.throws(
    () => plan({ ...base, entry: "desktop", arch: "ia32" }),
    /not available for linux-ia32/,
  );
  assert.throws(
    () => plan({ ...base, entry: "web", platform: "darwin" }),
    /not available for darwin-.*Use npx @nervekit\/desktop@latest instead/,
  );
});

test("a lost executable bit is restored, or the command to do it is given", () => {
  const modes = [];
  const denied = () => {
    throw new Error("EACCES");
  };
  ensureExecutable("/b", {
    accessSync: denied,
    chmodSync: (path, mode) => modes.push([path, mode]),
  });
  assert.deepEqual(modes, [["/b", 0o755]]);
  assert.throws(
    () => ensureExecutable("/b", { accessSync: denied, chmodSync: denied }),
    /sudo chmod \+x "\/b"/,
  );
});

test("--version and --help are answered without the binaries", () => {
  const manifest = { name: "@nervekit/web", version: "1.2.3" };
  assert.equal(
    information("web", manifest, ["--version"]),
    "@nervekit/web 1.2.3\n",
  );
  assert.match(information("web", manifest, ["-h"]), /--tailscale/);
  assert.equal(information("web", manifest, ["pair"]), undefined);
});

test("the child's exit code and signal become the launcher's", async () => {
  const run = async (script, stop) => {
    const host = Object.assign(new EventEmitter(), {
      pid: 1,
      killed: undefined,
      kill(_pid, signal) {
        this.killed = signal;
      },
    });
    const child = spawn(process.execPath, ["-e", script]);
    forward(child, host);
    if (stop) child.kill(stop);
    await new Promise((resolve) => child.once("exit", resolve));
    return host;
  };
  assert.equal((await run("process.exit(3)")).exitCode, 3);
  // Windows has no signals: only a child that its parent kills reports one.
  const signalled = await run("setInterval(() => {}, 1000)", "SIGTERM");
  assert.equal(signalled.killed, "SIGTERM");
  assert.equal(signalled.listenerCount("SIGINT"), 0);
});
