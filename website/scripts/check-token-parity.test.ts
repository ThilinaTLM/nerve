import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { compareTokenParity } from "./check-token-parity.ts";

const websiteRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const themeRust = readFileSync(
  join(websiteRoot, "../crates/nerve-ui/src/theme.rs"),
  "utf8",
);
const websiteCss = readFileSync(
  join(websiteRoot, "src/styles/tokens.css"),
  "utf8",
);

test("website shared theme tokens match the Nerve themes of the app", () => {
  assert.deepEqual(compareTokenParity(themeRust, websiteCss), []);
});

test("theme token drift is reported with its mode and token", () => {
  // Matched by pattern so repainting the palette does not silently disarm this.
  const lightBlockStart = websiteCss.indexOf(':root[data-theme="light"]');
  const drifted =
    websiteCss.slice(0, lightBlockStart) +
    websiteCss
      .slice(lightBlockStart)
      .replace(/--primary: [^;]+;/, "--primary: oklch(0.1 0 0);");
  assert.notEqual(drifted, websiteCss);
  assert.match(
    compareTokenParity(themeRust, drifted).join("\n"),
    /light --primary/,
  );
});
