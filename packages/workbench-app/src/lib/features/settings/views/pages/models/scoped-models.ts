import type { ModelInfo, ModelSelection } from "@nervekit/contracts/models";
import { modelKey } from "$lib/presentation/utils/model";
import {
  buildModelCatalog,
  type ModelCatalogEntry,
} from "$lib/presentation/utils/model-catalog";

export type ScopedModelRow = {
  selection: ModelSelection;
  /** Absent when the model is no longer available; pickers ignore it. */
  entry?: ModelCatalogEntry;
};

export type ScopedModelGroup = {
  /** Provider id, or "unavailable" for models that are gone. */
  id: string;
  label: string;
  rows: ScopedModelRow[];
};

/**
 * The scoped models by provider, in the composer's catalog order (provider,
 * then name). Models that are no longer available come last in their own group.
 */
export function scopedModelGroups(
  scoped: readonly ModelSelection[],
  available: ModelInfo[],
): ScopedModelGroup[] {
  const keys = new Set(scoped.map(modelKey));
  const groups = new Map<string, ScopedModelGroup>();
  for (const entry of buildModelCatalog(available)) {
    if (!keys.has(entry.key)) continue;
    const provider = entry.model.provider;
    let group = groups.get(provider);
    if (!group) {
      group = { id: provider, label: entry.providerLabel, rows: [] };
      groups.set(provider, group);
    }
    group.rows.push({
      selection: { provider, modelId: entry.model.modelId },
      entry,
    });
    keys.delete(entry.key);
  }
  const gone = scoped.filter((selection) => keys.has(modelKey(selection)));
  return [
    ...groups.values(),
    ...(gone.length
      ? [
          {
            id: "unavailable",
            label: "No longer available",
            rows: gone.map((selection) => ({ selection })),
          },
        ]
      : []),
  ];
}
