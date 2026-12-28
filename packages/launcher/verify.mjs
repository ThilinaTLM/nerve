// Installs packed tarballs from a registry on this machine and checks that what
// ships works here: only this platform's packages are installed, the launchers
// answer, and the server starts on an empty home and serves. Nothing is
// published and no live instance is touched.
// Usage: node packages/launcher/verify.mjs <folder with the tarballs> [folder]
// With a second folder, on Windows and macOS, it also opens the app's window
// and saves a picture of the screen there.
import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { createServer as createSocket } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { promisify } from "node:util";
import { platformBinaries } from "./platform.js";

const run = promisify(execFile);
const windows = process.platform === "win32";
const folder = resolve(process.argv[2] ?? "target/npm");
const screenshots = process.argv[3];
const work = mkdtempSync(join(tmpdir(), "nerve-verify-"));

const packages = new Map();
for (const file of readdirSync(folder).filter((name) =>
  name.endsWith(".tgz"),
)) {
  const tarball = join(folder, file);
  // By name: the tar of Git for Windows takes `D:` for a remote host.
  const { stdout } = await run("tar", ["-xOzf", file, "package/package.json"], {
    cwd: folder,
  });
  const manifest = JSON.parse(stdout);
  packages.set(manifest.name, { manifest, bytes: readFileSync(tarball) });
}
const launcher = packages.get("@nervekit/desktop");
assert.ok(launcher, `${folder} has no @nervekit/desktop tarball`);
const { version } = launcher.manifest;

let origin;
const registry = createServer((request, response) => {
  const path = decodeURIComponent(request.url.split("?")[0]).slice(1);
  const tarball = packages.get(path.replace(/^tarball\//, ""));
  if (path.startsWith("tarball/") && tarball)
    return response.end(tarball.bytes);
  const item = packages.get(path);
  // Packages of other platforms are optional, so npm goes on without them.
  if (!item) return response.writeHead(404).end("{}");
  const digest = createHash("sha512").update(item.bytes).digest("base64");
  response.setHeader("content-type", "application/json");
  response.end(
    JSON.stringify({
      name: path,
      "dist-tags": { latest: version },
      versions: {
        [version]: {
          ...item.manifest,
          dist: {
            tarball: `${origin}/tarball/${path}`,
            integrity: `sha512-${digest}`,
          },
        },
      },
    }),
  );
});
await new Promise((done) => registry.listen(0, "127.0.0.1", done));
origin = `http://127.0.0.1:${registry.address().port}`;

const config = join(work, "npmrc");
writeFileSync(config, `registry=${origin}/\n@nervekit:registry=${origin}/\n`);
writeFileSync(join(work, "package.json"), "{}");
const environment = {
  ...process.env,
  npm_config_userconfig: config,
  npm_config_cache: join(work, "cache"),
  NO_PROXY: "127.0.0.1",
  no_proxy: "127.0.0.1",
};
// npm is a batch file on Windows, which `execFile` cannot start; the program
// behind it is installed beside Node.
const [npmProgram, npmArgs] = windows
  ? [
      process.execPath,
      [join(dirname(process.execPath), "node_modules/npm/bin/npm-cli.js")],
    ]
  : ["npm", []];
const npm = (args) =>
  run(npmProgram, [...npmArgs, ...args], {
    cwd: work,
    env: environment,
    timeout: 300_000,
  });

async function freePort() {
  const socket = createSocket();
  await new Promise((done) => socket.listen(0, "127.0.0.1", done));
  const { port } = socket.address();
  await new Promise((done) => socket.close(done));
  return port;
}

/** This environment without the settings of a Nerve that runs here. */
function cleanEnvironment(settings) {
  const env = { ...process.env };
  for (const name of Object.keys(env))
    if (name.startsWith("NERVE_")) delete env[name];
  return Object.assign(env, settings);
}

/** Waits until the server of `home` is ready while `child` keeps running. */
async function ready(child, home, port) {
  let log = "";
  for (const stream of [child.stdout, child.stderr])
    stream.on("data", (chunk) => (log = (log + chunk).slice(-4000)));
  for (let attempt = 0; attempt < 600; attempt += 1) {
    assert.equal(child.exitCode, null, `it stopped:\n${log}`);
    const token = join(home, "secrets", "daemon-token");
    if (existsSync(token)) {
      const answer = await fetch(`http://127.0.0.1:${port}/api/health`, {
        headers: {
          authorization: `Bearer ${readFileSync(token, "utf8").trim()}`,
        },
      }).catch(() => undefined);
      if (answer?.ok && (await answer.text()).includes('"ready"')) return;
    }
    await sleep(100);
  }
  assert.fail(`the server was not ready:\n${log}`);
}

/** Starts `@nervekit/server` on an empty home and asks for its health. */
async function serve(launcher) {
  const home = join(work, "home");
  const port = await freePort();
  const env = cleanEnvironment({
    NERVE_HOST: "127.0.0.1",
    NERVE_PORT: String(port),
    NERVE_HTTPS_PORT: String(await freePort()),
    NERVE_ALLOW_REMOTE: "0",
    NERVE_MOBILE_HTTPS: "0",
    NERVE_SHUTDOWN_ON_STDIN_CLOSE: "1",
  });
  const server = spawn(process.execPath, [launcher, "--home", home], {
    env,
    stdio: ["pipe", "pipe", "pipe"],
  });
  const exited = new Promise((done) => server.once("exit", done));
  try {
    await ready(server, home, port);
  } finally {
    server.stdin.end();
    const kill = setTimeout(() => server.kill("SIGKILL"), 10_000);
    await exited;
    clearTimeout(kill);
  }
}

/**
 * Opens the app with its own server, as `npx @nervekit/desktop` does, and
 * leaves a picture of the screen in `folder` for a person to look at.
 */
async function openWindow(launcher, folder) {
  const home = join(work, "window-home");
  const port = await freePort();
  const args = ["--local", "--home", home, "--port", String(port)];
  args.push("--https-port", String(await freePort()));
  const app = spawn(process.execPath, [launcher, ...args], {
    env: cleanEnvironment(),
    stdio: ["ignore", "pipe", "pipe"],
  });
  const exited = new Promise((done) => app.once("exit", done));
  try {
    await ready(app, home, port);
    await sleep(10_000);
    mkdirSync(folder, { recursive: true });
    const name = `${process.platform}-${process.arch}.png`;
    const [program, options] = screenshot(join(folder, name));
    await run(program, options);
    assert.equal(app.exitCode, null, "the app stopped after it had started");
  } finally {
    if (windows)
      await run("taskkill", ["/pid", String(app.pid), "/t", "/f"]).catch(
        () => {},
      );
    else app.kill("SIGTERM");
    const kill = setTimeout(() => app.kill("SIGKILL"), 10_000);
    await exited;
    clearTimeout(kill);
  }
}

function screenshot(file) {
  if (!windows) return ["screencapture", ["-x", file]];
  const script = `
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $screen = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $image = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $canvas = [System.Drawing.Graphics]::FromImage($image)
    $canvas.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $image.Save('${file}')`;
  return ["powershell.exe", ["-NoProfile", "-Command", script]];
}

/** A PC without the Visual C++ redistributable must be able to start it. */
function assertStaticRuntime(path) {
  const program = readFileSync(path).toString("latin1").toLowerCase();
  for (const library of ["vcruntime140", "msvcp140"])
    assert.ok(!program.includes(`${library}.dll`), `${path} needs ${library}`);
}

try {
  const entries = ["desktop", "server"];
  if (packages.has("@nervekit/web") && process.platform === "linux")
    entries.push("web");
  await npm(["install", ...entries.map((e) => `@nervekit/${e}@${version}`)]);

  const installed = readdirSync(join(work, "node_modules", "@nervekit"));
  const wanted = new Set(entries);
  let server;
  for (const entry of entries) {
    const found = platformBinaries(entry, process.platform, process.arch);
    for (const { name, binary } of Object.values(found)) {
      wanted.add(name.split("/")[1]);
      const path = join(work, "node_modules", name, binary);
      assert.ok(existsSync(path), `${name} was not installed`);
      if (name === found.server.name) server = path;
      if (windows) assertStaticRuntime(path);
    }
    const bin = join(work, "node_modules", "@nervekit", entry, `${entry}.js`);
    for (const flag of ["--version", "--help"]) {
      const { stdout } = await run(process.execPath, [bin, flag]);
      assert.match(stdout, new RegExp(`@nervekit/${entry} ${version}`));
    }
  }
  assert.deepEqual(installed.sort(), [...wanted].sort());

  const { stdout } = await run(server, ["--version"]);
  assert.equal(stdout.trim(), `nerve-server ${version}`);
  // On Windows it is a program without a console, so it prints nothing here.
  if (!windows) {
    const { name, binary } = platformBinaries(
      "desktop",
      process.platform,
      process.arch,
    ).client;
    const app = join(work, "node_modules", name, binary);
    const shown = (await run(app, ["--version"])).stdout;
    assert.equal(shown.trim(), `nerve-gpui ${version}`);
  }
  await serve(join(work, "node_modules", "@nervekit", "server", "server.js"));
  if (screenshots)
    await openWindow(
      join(work, "node_modules", "@nervekit", "desktop", "desktop.js"),
      resolve(screenshots),
    );
  console.log(`ok: ${[...wanted].join(", ")} ${version}`);
} finally {
  registry.close();
  // Windows keeps the files of a stopped program busy for a moment.
  rmSync(work, { recursive: true, force: true, maxRetries: 20 });
}
