import assert from "node:assert/strict";
import test from "node:test";
import ts from "typescript";
import { mountedPaths, scanRust, scanTypeScript } from "./source-lists.ts";

test("texts of two words or more are listed, split at template holes", () => {
  const facts = scanTypeScript(
    ts,
    "a.ts",
    [
      'import "node:fs";',
      'const one = "word";',
      "const two = `File not found: ${path} (try ls)`;",
      'process.env.NERVE_HOME; env[\'HOME\']; run("--quiet", "daemon.json");',
      'test("keeps the order", () => {});',
    ].join("\n"),
  );
  assert.deepEqual(
    facts.texts.map((found) => [found.value, found.line]),
    [
      ["File not found: ", 3],
      [" (try ls)", 3],
      ["keeps the order", 5],
    ],
  );
  const values = (found: { value: string }[]) => found.map((f) => f.value);
  assert.deepEqual(values(facts.environment), ["NERVE_HOME", "HOME"]);
  assert.deepEqual(values(facts.flags), ["--quiet"]);
  assert.deepEqual(values(facts.storedFiles), ["daemon.json"]);
  assert.deepEqual(values(facts.tests), ["keeps the order"]);
});

test("a route carries every prefix it is mounted under", () => {
  const { routes, mounts } = scanTypeScript(
    ts,
    "r.ts",
    `function createHealthRoutes() { app.get("/health", h); }
     function createSettingsRoutes() { app.route("/", createHealthRoutes(x)); }
     function mount() { app.route("/api", createSettingsRoutes(x)); }`,
  );
  assert.deepEqual(mountedPaths(routes[0]!.value, routes[0]!.factory, mounts), [
    "/api/health",
  ]);
});

test("Rust tests and environment reads are listed", () => {
  const facts = scanRust(
    "a.rs",
    'let home = env::var("NERVE_HOME");\n#[tokio::test(flavor = "current_thread")]\nasync fn it_waits() {}\n',
  );
  assert.deepEqual(
    facts.environment.map((found) => found.value),
    ["NERVE_HOME"],
  );
  assert.deepEqual(
    facts.tests.map((found) => found.value),
    ["it_waits"],
  );
});
