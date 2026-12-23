import type { UpdateSettingsRequest } from "@nervekit/contracts/settings";

/**
 * The groups whose edits merge field by field: their fields are saved one by
 * one, so a later pending edit must not replace an earlier one.
 */
const NESTED = new Set([
  "application",
  "application/network",
  "application/network/tunnel",
  "application/diagnostics",
  "application/daemon",
  "application/electron",
  "application/resources",
  "ui",
  "desktop",
  "notifications",
  "notifications/events",
  "transcription",
  "speech",
  "logging",
]);

function merge(
  base: Record<string, unknown>,
  patch: Record<string, unknown>,
  path: string,
): Record<string, unknown> {
  const out = { ...base };
  for (const [key, value] of Object.entries(patch)) {
    const at = path ? `${path}/${key}` : key;
    const old = out[key];
    out[key] =
      NESTED.has(at) && old && value
        ? merge(
            old as Record<string, unknown>,
            value as Record<string, unknown>,
            at,
          )
        : value;
  }
  return out;
}

/** The pending settings patch with a newer edit on top. */
export function mergeSettingsPatch(
  base: UpdateSettingsRequest | undefined,
  patch: UpdateSettingsRequest,
): UpdateSettingsRequest {
  return merge(base ?? {}, patch, "");
}
