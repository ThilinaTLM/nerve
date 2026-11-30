import { filterCommandItems } from "@nervekit/ui-kit/collections/command-filter";
import type { ModelSelection } from "@nervekit/contracts/models";
import { modelKey } from "$lib/presentation/utils/model";
import {
  modelHasCapability,
  type ModelCatalogEntry,
} from "$lib/presentation/utils/model-catalog";

export type ResolvedPickerValue =
  | { kind: "none" }
  | { kind: "available"; entry: ModelCatalogEntry }
  | { kind: "unavailable"; selection: ModelSelection };

/** Key of the row that defers to the parent agent's model. */
export const INHERIT_PICKER_KEY = "inherit";

export type PickerListItem =
  | { kind: "header"; key: string; label: string }
  | { kind: "inherit"; key: typeof INHERIT_PICKER_KEY }
  | { kind: "unavailable"; key: string; selection: ModelSelection }
  | { kind: "model"; key: string; entry: ModelCatalogEntry };

/** A catalog entry as a command-list row: grouped by provider, searchable by
 * name, id, label, provider and capability words ("vision", "reasoning",
 * "long context").  */
export function modelCommandItem(entry: ModelCatalogEntry) {
  return {
    key: entry.key,
    label: entry.displayName,
    group: entry.providerLabel,
    keywords: [
      entry.model.modelId,
      entry.model.label,
      entry.model.provider,
      ...(modelHasCapability(entry.model, "vision") ? ["vision", "image"] : []),
      ...(modelHasCapability(entry.model, "reasoning")
        ? ["reasoning", "thinking"]
        : []),
      ...(modelHasCapability(entry.model, "long-context")
        ? ["long context", "long-context"]
        : []),
    ],
    entry,
  };
}

/** Classifies the stored value against the models the picker can offer. */
export function resolvePickerValue(
  entries: ModelCatalogEntry[],
  value: ModelSelection | undefined,
): ResolvedPickerValue {
  if (!value) return { kind: "none" };
  const key = modelKey(value);
  const entry = entries.find((candidate) => candidate.key === key);
  return entry
    ? { kind: "available", entry }
    : { kind: "unavailable", selection: value };
}

/** Rows of the single-model popover: the optional "use the parent's model"
 * row while not searching, a pinned unavailable selection, then the filtered
 * catalog. */
export function pickerListItems(options: {
  query: string;
  entries: ModelCatalogEntry[];
  resolved: ResolvedPickerValue;
  offerInherit?: boolean;
}): PickerListItem[] {
  const items: PickerListItem[] = [];
  if (options.offerInherit && !options.query.trim())
    items.push({ kind: "inherit", key: INHERIT_PICKER_KEY });
  if (options.resolved.kind === "unavailable") {
    items.push({
      kind: "unavailable",
      key: modelKey(options.resolved.selection),
      selection: options.resolved.selection,
    });
  }
  const commands = options.entries.map(modelCommandItem);
  for (const { group, items: matches } of filterCommandItems(
    commands,
    options.query,
  )) {
    items.push({ kind: "header", key: `header:${group}`, label: group });
    for (const { entry } of matches) {
      items.push({ kind: "model", key: entry.key, entry });
    }
  }
  return items;
}

/** Headers are presentation-only and never enter the keyboard option sequence. */
export function pickerNavigableItems(items: PickerListItem[]) {
  return items.filter((item) => item.kind !== "header");
}
