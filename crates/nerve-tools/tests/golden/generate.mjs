// pnpm exec tsx crates/nerve-tools/tests/golden/generate.mjs
// Writes what Node and the installed libraries answer. The Rust tests compare with it.
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { posix } from "node:path";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../../../..");
const require = createRequire(join(root, "packages/tools/package.json"));
const { parse } = require("shell-quote");
const { NodeHtmlMarkdown } = require("node-html-markdown");

const write = (name, value) =>
  writeFileSync(join(here, name), `${JSON.stringify(value)}\n`);

const patterns = [
  "*",
  "**",
  "*.ts",
  "src/*",
  "src/**",
  "src/**/*.ts",
  "**/*.md",
  "a?c",
  "[ab]*",
  "[!a]*",
  "{a,b}/*",
  "a{1..3}",
  "@(a|b)",
  "!(a)",
  "+(ab)",
  "?(a)b",
  ".env*",
  "**/.env",
  "git *",
  "git push *",
  "npm run test:*",
  "rm -rf *",
  "https://*.example.com/**",
  "https://example.com/*",
  "*://*",
  "a/*/c",
  "a/**/",
  "[[:alpha:]]",
  "[*]",
  "\\*",
  "#x",
  "!x",
  "",
  " ",
  "é*",
  "𝒳?",
  "src//a",
  "./a",
  "../*",
  "a[",
  "{a",
  "SRC/*",
  "git commit -m *",
];
const values = [
  "",
  "a",
  "ab",
  "abc",
  "abab",
  "b",
  "ac",
  "a1",
  "a2",
  "x.ts",
  "src",
  "src/",
  "src/a",
  "src/a.ts",
  "src/b/c.ts",
  "src/.hidden",
  "README.md",
  "docs/README.md",
  ".env",
  ".env.local",
  "a/.env",
  "git status",
  "git push origin main",
  "git commit -m a/b",
  "npm run test:unit",
  "rm -rf /tmp/x",
  "a/b/c",
  "a/c",
  "*",
  "#x",
  "!x",
  "é1",
  "𝒳y",
  "./a",
  "../a",
  "[",
  "{a",
  "https://docs.example.com/a/b",
  "https://example.com/a",
  "https://example.com/a/b",
  "http://x",
];
const glob = [];
for (const pattern of patterns) {
  for (const value of values) {
    let result;
    try {
      result = posix.matchesGlob(value, pattern);
    } catch {
      result = null;
    }
    glob.push([value, pattern, result]);
  }
}
// Node refuses a pattern this long; one case is enough.
glob.push(["a", "x".repeat(65537), null]);
write("glob.json", { platform: process.platform, cases: glob });

const commands = [
  "ls -la",
  "a && b || c; d | e",
  "echo 'a b' \"c d\"",
  "echo $HOME ${x} $1 $",
  "cat < in > out 2>&1",
  "a ;; b",
  "a ;& b",
  "a |& b",
  "a << b",
  "a <<< b",
  "a <> b",
  "a <& 0",
  "a >| f",
  "a &> f",
  "a &>> f",
  "r? ls",
  "ls *.ts",
  "(a)",
  "<(a) >(b)",
  "a & b",
  "a # c",
  "a#b",
  "echo $'a\\n'",
  "a\\ b",
  'echo "a\\"b"',
  "echo 'open",
  "echo 𝒳 é",
  "",
  "   ",
  "x=1 env y=2 cmd",
];
write(
  "shell.json",
  commands.map((command) => [command, parse(command, (key) => `$${key}`)]),
);

const pages = [
  "<h1>Title</h1><p>Some <b>bold</b>, <em>it</em> and <code>code</code>.</p>",
  "<ul><li>a<ul><li>b</li></ul></li></ul><ol start=3><li>c</li></ol>",
  '<a href="https://x.y/a b?q=1">link</a> <img src="/i.png" alt="i">',
  '<pre><code class="language-js">const a = `b`;\n</code></pre>',
  "<table><tr><th>a</th><th>b</th></tr><tr><td>1|2</td><td></td></tr></table>",
  "<blockquote><p>q</p></blockquote><hr><br>",
  "<html><head><title>t</title><style>x{}</style><script>y()</script></head><body>z &amp; &#x1F600; &nbsp; *_#</body></html>",
  "<div>unclosed <p>é 𝒳 &#xD800; </div>",
  "",
];
write(
  "html.json",
  pages.map((page) => [
    page,
    new NodeHtmlMarkdown().translate(page).trim().toWellFormed(),
  ]),
);

const { assessShellCommand } = await import(
  join(root, "packages/tools/src/policy/shell/assessment.ts")
);
const corpus = JSON.parse(
  readFileSync(join(here, "shell-commands.json"), "utf8"),
);
write(
  "assessment.json",
  corpus.map((command) => [command, assessShellCommand(command)]),
);
