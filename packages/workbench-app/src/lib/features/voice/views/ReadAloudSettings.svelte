<!--
  The Read aloud part of Settings › App › Voice: the switch, the speech model
  card (download, progress, remove), voice and speed, and the engine status.
-->
<script lang="ts">
import AudioLines from "@lucide/svelte/icons/audio-lines";
import Play from "@lucide/svelte/icons/play";
import Square from "@lucide/svelte/icons/square";
import Trash2 from "@lucide/svelte/icons/trash-2";
import { onMount } from "svelte";
import type {
  Settings,
  UpdateSettingsRequest,
} from "@nervekit/contracts/settings";
import {
  defaultSpeechSettings,
  type SpeechSettings,
  type SpeechSettingsPatch,
} from "@nervekit/contracts/speech";
import {
  FieldRow,
  PageItem,
  PageList,
  ToggleRow,
} from "@nervekit/ui-kit/components/composites/page";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import { IconAction } from "@nervekit/ui-kit/components/composites/icon-action";
import SelectField from "@nervekit/ui-kit/components/composites/select-field";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { Progress } from "@nervekit/ui-kit/components/ui/progress";
import { Skeleton } from "@nervekit/ui-kit/components/ui/skeleton";
import { SettingsSection } from "$lib/presentation/settings";
import {
  SPEED_CHOICES,
  VOICE_PREVIEW_ID,
  VOICE_PREVIEW_TEXT,
  effectiveVoice,
  engineAfterPacksChange,
  packProgress,
  packSummary,
  selectedModelPack,
  speechModelPacks,
  speechStatusLine,
  speedLabel,
  voiceChoices,
} from "../read-aloud-settings";
import { ReadAloudSettingsController } from "../read-aloud-settings.svelte";
import { speechPlayer } from "../speech-player.svelte";

type Props = {
  settingsDraft: Settings;
  onSettingsChange?: (
    patch: UpdateSettingsRequest,
    options?: { immediate?: boolean },
  ) => void;
};

let { settingsDraft, onSettingsChange }: Props = $props();

const controller = new ReadAloudSettingsController();

onMount(() => {
  controller.start();
  return () => controller.dispose();
});

// Older daemons may not send `speech` yet.
const speech = $derived<SpeechSettings>(
  settingsDraft.speech ?? defaultSpeechSettings,
);
const models = $derived(speechModelPacks(controller.packs));
const modelPack = $derived(selectedModelPack(speech, controller.packs));
const voiceItems = $derived(voiceChoices(modelPack?.voices ?? []));
const voice = $derived(effectiveVoice(speech, modelPack));
const speedItems = SPEED_CHOICES.map((value) => ({
  value: String(value),
  label: speedLabel(value),
}));
const previewing = $derived(speechPlayer.isPlaying(VOICE_PREVIEW_ID));
const statusState = $derived(controller.status?.state);

function saveSpeech(patch: SpeechSettingsPatch): void {
  settingsDraft.speech = { ...speech, ...patch } as SpeechSettings;
  onSettingsChange?.({ speech: patch }, { immediate: true });
}

function setEnabled(enabled: boolean): void {
  saveSpeech({ enabled });
  if (!enabled && speechPlayer.active) speechPlayer.stop();
}

// A newly installed model becomes the engine; a removed one stops being it.
$effect(() => {
  if (controller.loading) return;
  const next = engineAfterPacksChange(speech.engine, controller.packs);
  if (next !== undefined) saveSpeech({ engine: next });
});

function setVoice(value: string): void {
  saveSpeech({ voice: value });
}

function setSpeed(value: string): void {
  const speed = Number(value);
  if (Number.isFinite(speed)) saveSpeech({ speed });
}

function togglePreview(): void {
  if (previewing) {
    speechPlayer.stop();
    return;
  }
  speechPlayer.play({
    text: VOICE_PREVIEW_TEXT,
    messageId: VOICE_PREVIEW_ID,
    voice,
    speed: speech.speed,
  });
}
</script>

<SettingsSection id="read-aloud" title="Read aloud" divided>
  <ToggleRow
    label="Read aloud"
    description="Hear assistant messages from their context menu. The speech model runs on this computer; nothing is sent anywhere."
    checked={speech.enabled}
    onCheckedChange={setEnabled}
  />
</SettingsSection>

{#if speech.enabled}
  {#if controller.errorMessage}
    <Callout layout="block" tone="destructive" text={controller.errorMessage} />
  {/if}

  <SettingsSection
    title="Model"
    description="Downloaded once, then used offline."
    surface={false}
  >
    {#if controller.loading}
      <Skeleton class="h-14 w-full" />
    {:else if models.length === 0}
      <Callout
        layout="block"
        tone="neutral"
        text="This version of Nerve offers no speech models."
      />
    {:else}
      <PageList ariaLabel="Speech models">
        {#each models as pack (pack.id)}
          {@const progress = packProgress(pack)}
          <PageItem
            title={pack.title}
            icon={AudioLines}
            muted={pack.status === "unsupported"}
            summary={packSummary(pack)}
            problem={pack.status === "failed"
              ? `Download failed: ${pack.error ?? "unknown error"}`
              : undefined}
            problemAction={pack.status === "failed"
              ? {
                  label: "Try again",
                  onclick: () => void controller.install(pack.id),
                }
              : undefined}
          >
            {#snippet actions()}
              {#if pack.status === "not_installed"}
                <Button
                  variant="outline"
                  size="sm"
                  disabled={controller.downloading}
                  onclick={() => void controller.install(pack.id)}
                  >Download</Button
                >
              {:else if pack.status === "downloading"}
                <Button
                  variant="outline"
                  size="sm"
                  onclick={() => void controller.cancel(pack.id)}>Cancel</Button
                >
              {:else if pack.status === "installed"}
                <IconAction
                  icon={Trash2}
                  label="Remove"
                  tone="destructive"
                  onclick={() => void controller.remove(pack.id)}
                />
              {/if}
            {/snippet}
            {#if progress !== undefined}
              <Progress
                class="mt-1.5"
                value={progress}
                aria-label={`${pack.title} download progress`}
              />
            {/if}
          </PageItem>
        {/each}
      </PageList>
    {/if}
  </SettingsSection>

  {#if modelPack}
    <SettingsSection title="Playback" divided>
      <FieldRow label="Voice" layout="responsive">
        {#snippet control()}
          <div class="flex w-full min-w-0 items-center gap-1.5">
            <SelectField
              items={voiceItems}
              value={voice ?? ""}
              ariaLabel="Voice"
              class="min-w-0 flex-1"
              onValueChange={setVoice}
            />
            <IconAction
              icon={previewing ? Square : Play}
              label={previewing ? "Stop preview" : "Preview voice"}
              active={previewing}
              onclick={togglePreview}
            />
          </div>
        {/snippet}
      </FieldRow>
      <FieldRow label="Speed" layout="responsive">
        {#snippet control()}
          <SelectField
            items={speedItems}
            value={String(speech.speed)}
            ariaLabel="Speed"
            onValueChange={setSpeed}
          />
        {/snippet}
      </FieldRow>
      <FieldRow
        label="Status"
        description={speechStatusLine(controller.status)}
        layout="responsive"
      >
        {#snippet control()}
          <Button
            variant="outline"
            size="sm"
            disabled={statusState !== "ready"}
            onclick={() => void controller.unload()}>Unload</Button
          >
        {/snippet}
      </FieldRow>
    </SettingsSection>
  {/if}
{/if}
