export type JsonObject = Record<string, unknown>;

export function isJsonObject(value: unknown): value is JsonObject {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

/** Keys that tag the variant of a union value (`{ provider: "local", pack }`). */
const VARIANT_TAGS = ["kind", "type", "provider"] as const;

/** True when both objects carry the same tag key with different values: a different union variant. */
function isOtherVariant(original: JsonObject, upgraded: JsonObject): boolean {
  return VARIANT_TAGS.some(
    (tag) =>
      typeof original[tag] === "string" &&
      typeof upgraded[tag] === "string" &&
      original[tag] !== upgraded[tag],
  );
}

/**
 * Applies a partial upgraded shape without discarding fields the upgrader does
 * not know about. Objects are merged recursively; arrays and scalar values are
 * replaced, and so is an object that switches union variant (its `kind`,
 * `type` or `provider` changes), so the old variant's fields do not leak into
 * the new one. Neither input is mutated.
 */
export function mergePreservingUnknown(
  original: unknown,
  upgraded: unknown,
): unknown {
  if (
    !isJsonObject(original) ||
    !isJsonObject(upgraded) ||
    isOtherVariant(original, upgraded)
  ) {
    return structuredClone(upgraded);
  }

  const result: JsonObject = { ...structuredClone(original) };
  for (const [key, value] of Object.entries(upgraded)) {
    result[key] = mergePreservingUnknown(original[key], value);
  }
  return result;
}

/**
 * Recombines a read-schema projection with its raw input. Unlike upgrader
 * merging, arrays retain their projected length while recursively preserving
 * unknown fields on corresponding object elements.
 */
export function mergeParsedWithRaw(raw: unknown, parsed: unknown): unknown {
  if (Array.isArray(raw) && Array.isArray(parsed)) {
    return parsed.map((value, index) => mergeParsedWithRaw(raw[index], value));
  }
  if (!isJsonObject(raw) || !isJsonObject(parsed)) {
    return structuredClone(parsed);
  }

  const result: JsonObject = { ...structuredClone(raw) };
  for (const [key, value] of Object.entries(parsed)) {
    result[key] = mergeParsedWithRaw(raw[key], value);
  }
  return result;
}
