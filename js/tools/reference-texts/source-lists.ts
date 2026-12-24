// Lists read from the reference's source text with its TypeScript compiler.
import { createHash } from "node:crypto";
import { readdir, readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { join, relative } from "node:path";
import type TypeScript from "typescript";

/** Packages whose string literals a model can read (area 12, package 12.13). */
const MODEL_TEXT_ROOTS = [
  "contracts/src",
  "tools/src",
  "harness/src",
  "conversation-core/src",
  "workbench-server/src",
  "native/src",
];
/** Where environment variables, flags and file names of the product live. */
const PRODUCT_ROOTS = [
  ...MODEL_TEXT_ROOTS,
  "protocol/src",
  "primitives/src",
  "extensions/src",
  "desktop-shell/src",
  "nerve-gpui/crates",
];
const COMMAND_LINE = [
  "workbench-server/src/main.ts",
  "workbench-server/src/cli/",
  "desktop-shell/src/",
  "nerve-gpui/crates/nerve-desktop/src/",
  "nerve-gpui/crates/nerve-web-serve/src/",
];
const SKIPPED = new Set(["node_modules", "dist", "target", ".svelte-kit"]);
const TEST_FILE = /(\.(test|spec|fixture)\.|\/tests?\/|\/test-support\/)/;
const SHIPPED_ASSET = /\.(md|json|txt|toml|yaml|yml|d\.ts)$/;
const STORED_FILE =
  /^[\w./-]*[\w-]\.(json|jsonl|md|sqlite|db|pem|key|lock|log|toml|yaml)$/;

async function walk(directory: string): Promise<string[]> {
  let entries;
  try {
    entries = await readdir(directory, { withFileTypes: true });
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") return [];
    throw error;
  }
  const found = await Promise.all(
    entries
      .filter((entry) => !SKIPPED.has(entry.name))
      .map((entry) => {
        const path = join(directory, entry.name);
        if (entry.isDirectory()) return walk(path);
        return entry.isFile() ? [path] : [];
      }),
  );
  return found.flat().sort();
}

/** Two words or more: letters on both sides of whitespace. */
export function isText(value: string) {
  return /\p{L}[^\s]*\s+[^\s]*\p{L}/u.test(value);
}

export interface Found {
  value: string;
  file: string;
  line: number;
}

export interface FileFacts {
  texts: Found[];
  environment: Found[];
  flags: Found[];
  storedFiles: Found[];
  routes: (Found & { method: string; factory?: string })[];
  mounts: { prefix: string; factory: string; inside?: string }[];
  messageTypes: Found[];
  tests: Found[];
}

export function scanTypeScript(
  ts: typeof TypeScript,
  file: string,
  text: string,
): FileFacts {
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true);
  const facts: FileFacts = {
    texts: [],
    environment: [],
    flags: [],
    storedFiles: [],
    routes: [],
    mounts: [],
    messageTypes: [],
    tests: [],
  };
  const at = (node: TypeScript.Node, value: string): Found => ({
    value,
    file,
    line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1,
  });
  const literal = (node: TypeScript.Node | undefined) =>
    node && ts.isStringLiteralLike(node) ? node.text : undefined;

  const enclosingFunction = (node: TypeScript.Node): string | undefined => {
    for (let parent = node.parent; parent; parent = parent.parent)
      if (ts.isFunctionDeclaration(parent)) return parent.name?.text;
    return undefined;
  };

  const visit = (node: TypeScript.Node) => {
    if (
      ts.isStringLiteralLike(node) ||
      ts.isTemplateHead(node) ||
      ts.isTemplateMiddle(node) ||
      ts.isTemplateTail(node)
    ) {
      const value = node.text;
      if (isText(value)) facts.texts.push(at(node, value));
      if (/^NERVE_[A-Z0-9_]+$/.test(value))
        facts.environment.push(at(node, value));
      if (/^--[a-z][a-z0-9-]*$/.test(value)) facts.flags.push(at(node, value));
      if (STORED_FILE.test(value) && !value.startsWith("."))
        facts.storedFiles.push(at(node, value));
    }
    // `process.env.X`, `env.X`, `env["X"]`
    if (
      (ts.isPropertyAccessExpression(node) ||
        ts.isElementAccessExpression(node)) &&
      /(^|\.)env$/i.test(node.expression.getText(source))
    ) {
      const name = ts.isPropertyAccessExpression(node)
        ? node.name.text
        : literal(node.argumentExpression);
      if (name && /^[A-Z][A-Z0-9_]+$/.test(name))
        facts.environment.push(at(node, name));
    }
    if (ts.isCallExpression(node)) {
      const callee = node.expression;
      const first = literal(node.arguments[0]);
      if (ts.isPropertyAccessExpression(callee) && first?.startsWith("/")) {
        const method = callee.name.text;
        if (/^(get|post|put|patch|delete|all)$/.test(method))
          facts.routes.push({
            ...at(node, first),
            method,
            factory: enclosingFunction(node),
          });
        // `app.route("/api", createStatusRoutes(…))`
        const mounted = node.arguments[1];
        if (method === "route" && mounted && ts.isCallExpression(mounted))
          facts.mounts.push({
            prefix: first,
            factory: mounted.expression.getText(source),
            inside: enclosingFunction(node),
          });
      }
      if (ts.isIdentifier(callee) && first !== undefined) {
        if (callee.text === "typedMessageSchema")
          facts.messageTypes.push(at(node, first));
        if (callee.text === "test" || callee.text === "it")
          facts.tests.push(at(node, first));
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return facts;
}

/** Rust is only the native client here: environment, flags and test names. */
export function scanRust(file: string, text: string) {
  const found = (pattern: RegExp) =>
    [...text.matchAll(pattern)].map((match) => ({
      value: match[1]!,
      file,
      line: text.slice(0, match.index).split("\n").length,
    }));
  return {
    environment: found(
      /(?:env::var(?:_os)?\(|env!\(|"(?=NERVE_))\s*"?([A-Z][A-Z0-9_]+)"/g,
    ),
    flags: found(/"(--[a-z][a-z0-9-]*)"/g),
    tests: found(/#\[(?:tokio::)?test[^\]]*\]\s*(?:async\s+)?fn\s+(\w+)/g),
  };
}

/**
 * The paths a router is served under: every prefix its factory is mounted at,
 * through routers mounted in other routers.
 */
export function mountedPaths(
  path: string,
  factory: string | undefined,
  mounts: readonly { prefix: string; factory: string; inside?: string }[],
): string[] {
  const own = mounts.filter((mount) => mount.factory === factory);
  if (own.length === 0) return [path];
  const paths = own.flatMap((mount) =>
    mountedPaths(
      `${mount.prefix.replace(/\/$/, "")}${path}`,
      mount.inside,
      mounts,
    ),
  );
  return [...new Set(paths)];
}

/** One entry per value, with every place it was found. */
function grouped(found: Found[]) {
  const places = new Map<string, Set<string>>();
  for (const { value, file, line } of found) {
    const set = places.get(value) ?? new Set();
    places.set(value, set.add(`${file}:${line}`));
  }
  return [...places]
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([value, set]) => ({ value, at: [...set] }));
}

export async function sourceLists(reference: string) {
  const require = createRequire(join(reference, "package.json"));
  const ts = require("typescript") as typeof TypeScript;
  const packages = join(reference, "packages");

  const texts: Found[] = [];
  const environment: Found[] = [];
  const flags: Found[] = [];
  const storedFiles: Found[] = [];
  const routes: FileFacts["routes"] = [];
  const mounts: FileFacts["mounts"] = [];
  const messageTypes: Found[] = [];
  const tests: Found[] = [];
  const assets: { path: string; sha256: string }[] = [];
  const tables: { kind: string; name: string; at: string }[] = [];

  const allFiles = [
    ...(await walk(packages)),
    ...(await walk(join(reference, "scripts"))),
    ...(await walk(join(reference, "tests"))),
  ];
  for (const path of allFiles) {
    const file = relative(reference, path);
    const inPackages = relative(packages, path);
    const rust = file.endsWith(".rs");
    const typescript =
      /\.(ts|mts|cts|mjs)$/.test(file) && !/\.d\.ts$/.test(file);
    const isTest = TEST_FILE.test(`/${file}`);
    const product =
      !isTest &&
      PRODUCT_ROOTS.some((root) => inPackages.startsWith(`${root}/`));
    const modelRoot = MODEL_TEXT_ROOTS.some((root) =>
      inPackages.startsWith(`${root}/`),
    );
    const shipped =
      !isTest &&
      SHIPPED_ASSET.test(file) &&
      !/(^|\/)(package|tsconfig[\w.]*)\.json$|README\.md$/.test(file) &&
      (modelRoot || inPackages.startsWith("extensions/src/"));
    if (shipped)
      assets.push({
        path: file,
        sha256: createHash("sha256")
          .update(await readFile(path))
          .digest("hex"),
      });
    if (!rust && !typescript) continue;
    const text = await readFile(path, "utf8");
    if (rust) {
      const facts = scanRust(file, text);
      tests.push(...facts.tests);
      if (!isTest && !inPackages.includes("/tests/")) {
        environment.push(...facts.environment);
        if (COMMAND_LINE.some((prefix) => inPackages.startsWith(prefix)))
          flags.push(...facts.flags);
      }
      continue;
    }
    const facts = scanTypeScript(ts, file, text);
    // Old test cases count everywhere, not only in product packages.
    tests.push(...facts.tests);
    if (!product) continue;
    if (modelRoot) texts.push(...facts.texts);
    environment.push(...facts.environment);
    storedFiles.push(...facts.storedFiles);
    messageTypes.push(...facts.messageTypes);
    if (inPackages.startsWith("workbench-server/")) {
      routes.push(...facts.routes);
      mounts.push(...facts.mounts);
    }
    if (COMMAND_LINE.some((prefix) => inPackages.startsWith(prefix)))
      flags.push(...facts.flags);
    for (const match of text.matchAll(
      /CREATE\s+(?:VIRTUAL\s+|UNIQUE\s+)?(TABLE|INDEX|TRIGGER|VIEW)\s+(?:IF NOT EXISTS\s+)?([a-z_]\w*)/g,
    ))
      tables.push({
        kind: match[1]!.toLowerCase(),
        name: match[2]!,
        at: `${file}:${text.slice(0, match.index).split("\n").length}`,
      });
  }

  return {
    "model-texts": grouped(texts),
    "environment-variables": grouped(environment),
    "command-line-flags": grouped(flags),
    "stored-files": grouped(storedFiles),
    "http-routes": routes.flatMap(({ method, value, file, line, factory }) =>
      mountedPaths(value, factory, mounts).map((path) => ({
        method: method.toUpperCase(),
        path,
        at: `${file}:${line}`,
      })),
    ),
    "message-types": grouped(messageTypes),
    "database-objects": tables,
    "shipped-assets": assets,
    "test-cases": tests.map(({ value, file, line }) => ({
      name: value,
      at: `${file}:${line}`,
    })),
  };
}
