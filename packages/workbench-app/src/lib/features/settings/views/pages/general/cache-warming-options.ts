import type { CacheWarmingSettings } from "@nervekit/contracts/settings";
import type { SelectItem } from "@nervekit/ui-kit/components/composites/select-field";

export const cacheWarmingModeOptions: (SelectItem & {
  value: CacheWarmingSettings["mode"];
})[] = [
  {
    value: "streaming",
    label: "While working",
    detail: "While a tool, command or sub-agent is running",
  },
  {
    value: "idle",
    label: "While working and idle",
    detail: "Also while waiting for you, when it pays off",
  },
];
