// The string literals of Rust source, unescaped. A small lexer: it knows
// comments, string, raw string, byte string and character literals, which is all
// that decides where a literal begins and ends.

const SIMPLE: Record<string, string> = {
  n: "\n",
  r: "\r",
  t: "\t",
  "0": "\0",
  "\\": "\\",
  '"': '"',
  "'": "'",
};

export function rustLiterals(source: string): string[] {
  const found: string[] = [];
  /** `concat!(…)` joins its literals; its pieces are collected here. */
  let joined: { depth: number; text: string } | undefined;
  let depth = 0;
  let i = 0;
  const add = (value: string) => {
    if (joined) joined.text += value;
    else found.push(value);
  };
  while (i < source.length) {
    const c = source[i]!;
    if (c === "/" && source[i + 1] === "/") {
      const end = source.indexOf("\n", i);
      i = end < 0 ? source.length : end;
    } else if (c === "/" && source[i + 1] === "*") {
      const end = source.indexOf("*/", i + 2);
      i = end < 0 ? source.length : end + 2;
    } else if (/[A-Za-z_]/.test(c)) {
      const word = /[A-Za-z0-9_]*/y;
      word.lastIndex = i;
      const name = word.exec(source)![0];
      i += name.length;
      if (name === "r" || name === "br" || name === "cr") {
        const open = /(#*)"/y;
        open.lastIndex = i;
        const raw = open.exec(source);
        if (raw) {
          const close = `"${raw[1]}`;
          const start = i + raw[0].length;
          const end = source.indexOf(close, start);
          add(source.slice(start, end));
          i = end + close.length;
        }
      } else if (
        name === "concat" &&
        /^!\s*[([]/.test(source.slice(i, i + 9))
      ) {
        joined ??= { depth, text: "" };
      }
    } else if (c === '"') {
      let value = "";
      for (i += 1; i < source.length && source[i] !== '"'; i += 1) {
        if (source[i] !== "\\") {
          value += source[i];
          continue;
        }
        const next = source[++i]!;
        if (next === "\n" || next === "\r") {
          while (/\s/.test(source[i + 1] ?? "")) i += 1;
        } else if (next === "x") {
          value += String.fromCharCode(
            parseInt(source.slice(i + 1, i + 3), 16),
          );
          i += 2;
        } else if (next === "u") {
          const end = source.indexOf("}", i);
          value += String.fromCodePoint(
            parseInt(source.slice(i + 2, end).replaceAll("_", ""), 16),
          );
          i = end;
        } else value += SIMPLE[next] ?? next;
      }
      i += 1;
      add(value);
    } else if (c === "'") {
      // A character literal closes; a lifetime does not.
      const char = /'(\\u\{[0-9a-fA-F_]+\}|\\x..|\\.|[^\\'])'/y;
      char.lastIndex = i;
      i += char.exec(source)?.[0].length ?? 1;
    } else {
      if (c === "(" || c === "[") depth += 1;
      if (c === ")" || c === "]") {
        depth -= 1;
        if (joined && depth === joined.depth) {
          found.push(joined.text);
          joined = undefined;
        }
      }
      i += 1;
    }
  }
  return found;
}

/** The static parts of a `format!` string, with `{{` and `}}` as braces. */
export function formatPieces(literal: string): string[] {
  return literal
    .split(/(?<!\{)\{(?!\{)[^{}]*\}/)
    .map((piece) => piece.replaceAll("{{", "{").replaceAll("}}", "}"))
    .filter((piece) => piece !== "");
}
