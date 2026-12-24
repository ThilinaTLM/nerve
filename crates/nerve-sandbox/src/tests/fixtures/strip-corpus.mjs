// Writes strip-corpus.jsonl: what Node's stripTypeScriptTypes returns for odd inputs.
// Run with the Node version the old server pins: `node strip-corpus.mjs`.
import { writeFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";

const inputs = [
  "", "  ", "\n", "#!/usr/bin/env node\nlet a: number = 1", "\uFEFFlet a: number = 1",
  "enum A {}", "const enum A { x }", "declare enum A { x }", "namespace N {}", "namespace N { export const a = 1 }",
  "module M {}", "module M { export const a = 1 }", "declare module 'x' { export const a: number }", "declare global { interface Window { a: 1 } }",
  "class C { constructor(private a: number) {} }", "class C { constructor(readonly a) {} }", "import x = require('y')", "export = 1",
  "const x: = 1", "return 1", "<a/>", "const a = <div/>", "const a = <number>b", "let a = (", "}", "const s = 'abc", "/* x", "`abc",
  "@dec class C {}", "class C { @dec m() {} }", "abstract class C { abstract m(): void; private x?: string; declare y: number }",
  "function f(this: Window, a?: number): asserts a is number {}", "const f = <T,>(a: T): T => a", "let x = y as unknown as string", "let x = y satisfies Z", "let x = y!",
  "let x = a\n<T>(1)", "foo<string>\n(1)", "const a = 1\nfoo as any\n[1].map(x => x)", "const x = y as any\n(1)", "let a\n: number\n= 1",
  "const f = (a): a is\nstring => true", "const f = ():\nnumber => 1", "function f<\nT\n>(\n) {}", "async\n<T>(a) => a", "yield = 1",
  "return\n", "await sdk.files.read('a')", "const x = 1; x", "import type { A } from 'b'; export type { A }", "import { type A, b } from 'c'",
  "type é = string; const 𝒳: é = '𝒳𝒳'", "const a: '😀' = '😀' as const; a", "interface I { a: 1 }\nI", "const a\u2028: number\u2028= 1",
  "enum A {}\nconst x: = 1", "with (a) {}", "var yield: number = 010", "for await (const x of y) {}", "export default interface I {}",
  "public x", "let x: number satisfies", "a?.b!!.c<d>?.()", "let { a, b }: { a: number; b: string } = c", "if (a) enum B {}",
];
const lines = inputs.map((code) => {
  try {
    const out = stripTypeScriptTypes(code, { mode: "strip" });
    return JSON.stringify({ code, out });
  } catch (error) {
    return JSON.stringify({ code, err: [error.code, error.message] });
  }
});
writeFileSync(
  new URL("strip-corpus.jsonl", import.meta.url),
  `${lines.join("\n")}\n`,
);
