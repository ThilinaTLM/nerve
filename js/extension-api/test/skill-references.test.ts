// The `configure-nerve` skill points agents at declarations as `Symbol`
// (`reference/extensions/api/extension-api/<file>.d.ts`). Each pointer must name
// an export of the source that file is built from.
import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const references = join(
  root,
  "../../assets/skills/configure-nerve/reference/extensions",
);
const pointer =
  /`(\w+)` \(`reference\/extensions\/api\/extension-(api|sdk)\/([\w/-]+)\.d\.ts`\)/g;

test("declaration pointers in the extension references name real exports", async () => {
  let count = 0;
  for (const name of await readdir(references)) {
    if (!name.endsWith(".md")) continue;
    const text = await readFile(join(references, name), "utf8");
    for (const [, symbol, owner, file] of text.matchAll(pointer)) {
      assert.equal(owner, "api", `${name}: ${symbol} has no shipped file`);
      const source = await readFile(join(root, "src", `${file}.ts`), "utf8");
      assert.match(
        source,
        new RegExp(
          `export (?:declare )?(?:const|function|type|interface|class) ${symbol}\\b|export (?:type )?\\{[^}]*\\b${symbol}\\b[^}]*\\} from`,
        ),
        `${name}: ${symbol} is not exported by ${file}.d.ts`,
      );
      count++;
    }
  }
  assert.ok(count > 0, "no pointers found");
});
