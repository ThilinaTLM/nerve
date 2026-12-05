<!--
  Settings › App › Read aloud header: the feature switch. It turns on only
  with the model installed; the page body explains how to get it.
-->
<script lang="ts">
import type {
  Settings,
  UpdateSettingsRequest,
} from "@nervekit/contracts/settings";
import {
  defaultSpeechSettings,
  type SpeechSettings,
} from "@nervekit/contracts/speech";
import { Switch } from "@nervekit/ui-kit/components/ui/switch";
import {
  readAloudModelPack,
  readAloudSwitch,
  saveSpeechSettings,
} from "../read-aloud-settings";
import type { ReadAloudSettingsController } from "../read-aloud-settings.svelte";
import { speechPlayer } from "../speech-player.svelte";

type Props = {
  controller: ReadAloudSettingsController;
  settingsDraft: Settings;
  onSettingsChange?: (
    patch: UpdateSettingsRequest,
    options?: { immediate?: boolean },
  ) => void;
};

let { controller, settingsDraft, onSettingsChange }: Props = $props();

// Older daemons may not send `speech` yet.
const speech = $derived<SpeechSettings>(
  settingsDraft.speech ?? defaultSpeechSettings,
);
const modelPack = $derived(readAloudModelPack(speech, controller.packs));
const toggle = $derived(readAloudSwitch(speech, modelPack));

function setEnabled(enabled: boolean): void {
  if (enabled && modelPack?.status !== "installed") return;
  saveSpeechSettings(settingsDraft, onSettingsChange, {
    enabled,
    ...(enabled && modelPack && speech.engine?.pack !== modelPack.id
      ? { engine: { kind: "local" as const, pack: modelPack.id } }
      : {}),
  });
  if (!enabled && speechPlayer.active) speechPlayer.stop();
}
</script>

<Switch
  checked={toggle.checked}
  disabled={toggle.disabled}
  aria-label="Read aloud"
  onCheckedChange={setEnabled}
/>
