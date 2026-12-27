import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { CliError, defineCli } from "../../js/tools/cli/main.ts";

/* The website's palette follows the product's: the colour inputs of the Nerve
 * light and dark themes in `crates/nerve-ui/src/theme.rs`. */
export const sharedInputTokens = Object.freeze([
  "background",
  "foreground",
  "primary",
  "success",
  "warning",
  "info",
  "destructive",
]);

export function compareTokenParity(
  themeRust: string,
  websiteCss: string,
): string[] {
  const failures: string[] = [];
  for (const [mode, theme] of [
    ["light", "NerveLight"],
    ["dark", "NerveDark"],
  ] as const) {
    const start = themeRust.indexOf(`ThemeId::${theme} => ThemeInputs {`);
    if (start < 0) throw new Error(`Missing theme ${theme}`);
    const inputs = themeRust.slice(start, themeRust.indexOf("steps:", start));
    const selector = websiteCss.indexOf(`:root[data-theme="${mode}"]`);
    if (selector < 0) throw new Error(`Missing theme selector ${mode}`);
    const block = websiteCss.slice(selector, websiteCss.indexOf("}", selector));
    for (const token of sharedInputTokens) {
      const expected = numbers(
        new RegExp(`\\b${token}: oklch\\(([^)]*)\\)`).exec(inputs)?.[1],
      );
      const actual = numbers(
        new RegExp(`--${token}:\\s*oklch\\(([^)]*)\\)`).exec(block)?.[1],
      );
      if (expected !== actual)
        failures.push(
          `${mode} --${token}: expected oklch(${expected}), found oklch(${actual})`,
        );
    }
  }
  return failures;
}

/** `0.5, 0.19, 27.0` and `0.5 0.19 27` alike. */
function numbers(list: string | undefined): string {
  return (
    list
      ?.trim()
      .split(/[\s,]+/)
      .map(Number)
      .join(" ") ?? "<missing>"
  );
}

function main(): void {
  const website = join(dirname(fileURLToPath(import.meta.url)), "..");
  const failures = compareTokenParity(
    readFileSync(join(website, "../crates/nerve-ui/src/theme.rs"), "utf8"),
    readFileSync(join(website, "src/styles/tokens.css"), "utf8"),
  );
  if (failures.length === 0) return;
  throw new CliError(
    [
      "Website theme token parity check failed:",
      ...failures.map((failure) => `- ${failure}`),
    ].join("\n"),
  );
}

await defineCli(import.meta.url, main);
