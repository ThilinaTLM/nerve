import type { ToolOutputClearingSettings } from "@nervekit/contracts/settings";
import type { SelectItem } from "@nervekit/ui-kit/components/composites/select-field";

export const toolOutputClearingModeOptions: (SelectItem & {
  value: ToolOutputClearingSettings["mode"];
})[] = [
  {
    value: "aggressive",
    label: "Aggressive",
    detail: "Keep about 5,000 tokens of recent output",
  },
  {
    value: "balanced",
    label: "Balanced",
    detail: "Keep about 10,000 tokens of recent output",
  },
  {
    value: "conservative",
    label: "Conservative",
    detail: "Keep about 20,000 tokens of recent output",
  },
];
