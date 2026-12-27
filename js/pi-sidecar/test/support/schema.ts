import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

type Schema = Record<string, unknown>;

export const schema = JSON.parse(
  readFileSync(new URL("../../protocol/schema.json", import.meta.url), "utf8"),
) as {
  $defs: Record<string, Schema>;
  "x-methods": Record<
    string,
    {
      direction: "toSidecar" | "toServer";
      params: Schema;
      result: Schema;
      event?: Schema;
    }
  >;
};

const KNOWN = new Set(
  "$ref oneOf anyOf const enum type properties required additionalProperties items description x-binary".split(
    " ",
  ),
);

function typeOf(value: unknown): string {
  if (value === null) return "null";
  if (Array.isArray(value)) return "array";
  if (Number.isInteger(value)) return "integer";
  return typeof value;
}

/** The subset of JSON Schema that protocol/schema.json uses. */
export function errors(node: Schema, value: unknown, at = "$"): string[] {
  for (const key of Object.keys(node))
    assert.ok(KNOWN.has(key), `schema keyword ${key} is not checked`);
  if (node["x-binary"])
    return value instanceof Uint8Array ? [] : [`${at}: not binary`];
  if (node.$ref) {
    const name = String(node.$ref).replace("#/$defs/", "");
    return errors(schema.$defs[name], value, at);
  }
  for (const key of ["oneOf", "anyOf"] as const) {
    if (!node[key]) continue;
    const results = (node[key] as Schema[]).map((branch) =>
      errors(branch, value, at),
    );
    const matches = results.filter((result) => result.length === 0).length;
    if (matches === 0) return [`${at}: no branch (${results[0][0]})`];
    if (key === "oneOf" && matches > 1) return [`${at}: two branches`];
    return [];
  }
  if ("const" in node)
    return value === node.const ? [] : [`${at}: not ${String(node.const)}`];
  if (node.enum)
    return (node.enum as unknown[]).includes(value)
      ? []
      : [`${at}: ${String(value)} not in enum`];
  const actual = typeOf(value);
  if (
    node.type &&
    node.type !== actual &&
    !(node.type === "number" && actual === "integer")
  )
    return [`${at}: ${actual} is not ${String(node.type)}`];
  if (actual === "array" && node.items)
    return (value as unknown[]).flatMap((item, index) =>
      errors(node.items as Schema, item, `${at}[${index}]`),
    );
  if (actual !== "object") return [];
  const record = value as Record<string, unknown>;
  const properties = (node.properties ?? {}) as Record<string, Schema>;
  const extra = node.additionalProperties;
  return [
    ...((node.required ?? []) as string[])
      .filter((key) => record[key] === undefined)
      .map((key) => `${at}.${key}: missing`),
    ...Object.entries(record).flatMap(([key, child]) => {
      if (child === undefined) return [];
      if (properties[key])
        return errors(properties[key], child, `${at}.${key}`);
      if (extra === false) return [`${at}.${key}: unexpected`];
      return typeof extra === "object"
        ? errors(extra as Schema, child, `${at}.${key}`)
        : [];
    }),
  ];
}

/** Fails unless `value` is a valid `part` of `method`. */
export function check(
  method: string,
  part: "params" | "result" | "event",
  value: unknown,
): void {
  const definition = schema["x-methods"][method];
  assert.ok(definition?.[part], `${method} has no ${part} schema`);
  assert.deepEqual(
    errors(definition[part], value),
    [],
    `${method} ${part}: ${JSON.stringify(value)?.slice(0, 500)}`,
  );
}

export function checkFrame(frame: unknown): void {
  assert.deepEqual(errors(schema.$defs.Frame, frame), []);
}
