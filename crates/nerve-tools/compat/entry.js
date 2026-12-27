// The JavaScript libraries whose behaviour the tools keep, run in QuickJS.
// `build.mjs` bundles this file into `assets/compat.bundle.js`.
import "./globals.js";
import { formatPatch, OMIT_HEADERS, structuredPatch } from "diff";
import { Minimatch } from "./vendor/node-minimatch.cjs";
import { NodeHtmlMarkdown } from "node-html-markdown";
import { parse as shellParse } from "shell-quote";
import { Value } from "typebox/value";

const matchers = new Map();
const schemas = new Map();

function cached(cache, key, build) {
  let value = cache.get(key);
  if (value === undefined) {
    value = build();
    if (cache.size >= 1000) cache.delete(cache.keys().next().value);
    cache.set(key, value);
  }
  return value;
}

globalThis.compat = {
  // `path.posix.matchesGlob`, with the options of Node's `internal/fs/glob`.
  // Throws as Node does for a pattern that is too long.
  glob(path, pattern, nocase) {
    const matcher = cached(
      matchers,
      `${nocase ? 1 : 0}${pattern}`,
      () =>
        new Minimatch(pattern, {
          nocase,
          windowsPathsNoEscape: true,
          nonegate: true,
          nocomment: true,
          optimizationLevel: 2,
          platform: "posix",
          nocaseMagicOnly: true,
        }),
    );
    return matcher.match(path);
  },

  shellParse(command) {
    const entries = shellParse(command, (key) => `$${key}`);
    return JSON.stringify(entries, (_key, value) =>
      typeof value === "string" ? value.toWellFormed() : value,
    );
  },

  // Returns undefined for valid arguments, else the errors as JSON.
  checkArguments(schemaText, argumentsText) {
    const schema = cached(schemas, schemaText, () => JSON.parse(schemaText));
    const args = JSON.parse(argumentsText);
    if (Value.Check(schema, args)) return undefined;
    return JSON.stringify(
      Value.Errors(schema, args).map((error) => ({
        keyword: error.keyword,
        instancePath: error.instancePath,
        message: error.message,
        requiredProperties: error.params?.requiredProperties,
      })),
      (_key, value) =>
        typeof value === "string" ? value.toWellFormed() : value,
    );
  },

  // `generateDiffString` of `edit`.
  diff(before, after) {
    const patch = structuredPatch("", "", before, after, undefined, undefined, {
      context: 3,
    });
    const diff = formatPatch(patch, OMIT_HEADERS).toWellFormed();
    return diff.endsWith("\n") ? diff.slice(0, -1) : diff;
  },

  htmlToMarkdown(source) {
    return new NodeHtmlMarkdown().translate(source).trim().toWellFormed();
  },
};
