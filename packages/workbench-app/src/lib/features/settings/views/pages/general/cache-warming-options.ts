import type { CacheWarmingSettings } from "@nervekit/contracts/settings";
import type { SelectItem } from "@nervekit/ui-kit/components/composites/select-field";

export const cacheWarmingModeOptions: (SelectItem & {
  value: CacheWarmingSettings["mode"];
})[] = [
  {
    value: "streaming",
    label: "While working",
    detail: "While a tool, background command or sub-agent is still running.",
  },
  {
    value: "idle",
    label: "While working and idle",
    detail:
      "Also after a reply or while waiting for your approval or answer, when the expected savings justify it.",
  },
];
