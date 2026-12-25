// pnpm exec tsx crates/nerve-tools/tests/golden/python.mjs
// What `python_exec` of the TypeScript code answers. Needs the built native addon and
// `python3`. `$DIR` stands for the run's folder.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const { executePython } = await import(
  join(here, "../../../../packages/tools/src/execution/python/python.ts")
);
const root = mkdtempSync(join(tmpdir(), "nerve-python-golden-"));
writeFileSync(join(root, "sibling.py"), "VALUE = 'from sibling'\n");
writeFileSync(
  join(root, "script.py"),
  "import sibling\nprint(sibling.VALUE)\n",
);

const inline = (code, extra = {}) => ({ args: { code, ...extra } });
const cases = [
  inline("print('hello')"),
  inline("pass"),
  inline(
    "import sys\nprint('out', flush=True)\nimport time; time.sleep(0.3)\nsys.stderr.write('err\\n')\nsys.exit(3)",
  ),
  inline("import os\nprint(os.environ['GREETING'])", {
    env: { GREETING: "hi", B: "" },
  }),
  inline("for i in range(700): print('line', i)"),
  inline("for i in range(3000): print('row', i, 'é' * 20)"),
  inline("print('x' * 40000)"),
  inline(
    "import os\nd = os.environ['NERVE_PYTHON_ARTIFACT_DIR']\nfor n in ('b.json', 'a.txt', 'c.png', 'd.bin'):\n    open(os.path.join(d, n), 'w').write(n)\nprint('wrote')",
  ),
  {
    ...inline(
      "import os\nopen(os.path.join(os.environ['NERVE_PYTHON_ARTIFACT_DIR'], 'a.txt'), 'w').write('x')",
    ),
    allowFileWrite: false,
  },
  { args: { path: "script.py" } },
  { args: { code: "input()" } },
  { ...inline("open('denied.txt', 'w')"), allowFileWrite: false },
  {
    ...inline("import socket\nsocket.socket()"),
    allowNetwork: false,
  },
  { args: {} },
  { args: { code: "1", path: "script.py" } },
  { args: { code: "  " } },
  { args: { path: "missing.py" } },
  { args: { path: "." } },
  { args: { code: "1", cwd: "nowhere" } },
  { args: { code: "1", cwd: "script.py" } },
  { args: { code: "1", env: { API_TOKEN: "x" } } },
  { args: { code: "1", env: { A: 1 } } },
];

const results = [];
for (const [index, input] of cases.entries()) {
  const artifactDir = join(root, `files-${index}`);
  mkdirSync(artifactDir);
  let outcome;
  try {
    const result = await executePython(input.args, {
      cwd: root,
      artifactDir,
      pythonRuntime: {
        command: "python3",
        args: [],
        displayPath: "/usr/bin/python3",
        version: "3.0.0",
        source: "path",
      },
      pythonPolicy: {
        allowNetwork: input.allowNetwork ?? true,
        allowFileWrite: input.allowFileWrite ?? true,
      },
    });
    delete result.details.durationMs;
    outcome = { result };
  } catch (error) {
    outcome = { error: error.message };
  }
  // Tracebacks name files of the runner's temporary folder.
  const text = JSON.stringify(outcome)
    .replaceAll(artifactDir, "$DIR/files")
    .replaceAll(root, "$DIR")
    .replace(/\/[^"\\ ]*nerve-python-[A-Za-z0-9_]{6}\//g, "$WORK/");
  results.push({ ...input, ...JSON.parse(text) });
}
rmSync(root, { recursive: true, force: true });
writeFileSync(join(here, "python.json"), `${JSON.stringify(results)}\n`);
console.log(results.length);
