import { defineFileRule } from "./policy.ts";

/**
 * A `#[cfg(test)]` attribute group followed by a private `mod` item. Group 1 is the
 * attribute lines, group 2 the module name, group 3 `{` (inline) or `;` (file).
 */
const testModule =
  /^#\[cfg\(test\)\]\n((?:#\[.*\]\n)*)mod ([a-z0-9_]+)\s*([{;])/gm;

/**
 * Rust unit tests live in `tests/<source stem>.rs` beside the source file, declared
 * with `#[path]`, so agents reading the source do not also load its tests.
 */
export function rustTestModuleViolations(text: string): string[] {
  const violations: string[] = [];
  for (const match of text.matchAll(testModule)) {
    const [, attributes, name, opener] = match;
    if (opener === "{")
      violations.push(
        `inline test module \`${name}\`: move it to tests/<source stem>.rs and declare it with #[path]`,
      );
    else if (!/^#\[path = "tests\/[^"]+\.rs"\]$/m.test(attributes ?? ""))
      violations.push(
        `test module \`${name}\` needs #[path = "tests/<source stem>.rs"]`,
      );
  }
  return violations;
}

export const rustTestModuleRule = defineFileRule(
  "rust-test-modules",
  'Rust unit tests live in tests/<source stem>.rs, declared with #[cfg(test)] #[path = "tests/…"] mod tests;',
  (file, read) =>
    file.startsWith("packages/") && file.endsWith(".rs")
      ? rustTestModuleViolations(read())
      : [],
);
