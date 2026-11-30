import type { CacheWarmingMode } from "@nervekit/contracts/settings";
import type { SelectItem } from "@nervekit/ui-kit/components/composites/select-field";

export const cacheWarmingOptions: (SelectItem & { value: CacheWarmingMode })[] =
  [
    { value: "off", label: "Off" },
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
