<!--
  Settings › App › Dictation header: the feature switch. It turns on only when
  the model in effect can be used; the page body says how to get there.
-->
<script lang="ts">
import type { Settings } from "@nervekit/contracts/settings";
import { Switch } from "@nervekit/ui-kit/components/ui/switch";
import { dictationStatus } from "$lib/application/dictation/dictation-status.svelte";
import type { SettingsChange } from "../settings-change";
import {
  dictationSwitch,
  effectiveModel,
  saveTranscriptionSettings,
} from "./dictation-settings";
import type { DictationSettingsController } from "./dictation-settings-controller.svelte";

type Props = {
  controller: DictationSettingsController;
  settingsDraft: Settings;
  onSettingsChange?: SettingsChange;
  /** The ChatGPT sign-in its models need is connected. */
  chatGptConnected: boolean;
};

let { controller, settingsDraft, onSettingsChange, chatGptConnected }: Props =
  $props();

const model = $derived(
  effectiveModel(settingsDraft.transcription.model, dictationStatus.dictation),
);
const toggle = $derived(
  dictationSwitch(
    settingsDraft.transcription,
    model,
    controller.packs,
    chatGptConnected,
  ),
);

function setEnabled(enabled: boolean): void {
  if (enabled && toggle.disabled) return;
  saveTranscriptionSettings(settingsDraft, onSettingsChange, { enabled });
}
</script>

<Switch
  checked={toggle.checked}
  disabled={toggle.disabled}
  aria-label="Dictation"
  data-tour-id="setup-dictation-switch"
  onCheckedChange={setEnabled}
/>
