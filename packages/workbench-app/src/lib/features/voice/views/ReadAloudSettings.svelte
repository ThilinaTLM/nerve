<!--
  Settings › App › Read aloud body: the download notice, the speech model
  (download, progress, delete, load state) and playback. The feature switch is
  in the page header (`ReadAloudPageActions`), sharing the controller.
-->
<script lang="ts">
import AudioLines from "@lucide/svelte/icons/audio-lines";
import Download from "@lucide/svelte/icons/download";
import Play from "@lucide/svelte/icons/play";
import Square from "@lucide/svelte/icons/square";
import Trash2 from "@lucide/svelte/icons/trash-2";
import { onMount } from "svelte";
import type {
  Settings,
  UpdateSettingsRequest,
} from "@nervekit/contracts/settings";
import type { PackState } from "@nervekit/contracts/packs";
import {
  defaultSpeechSettings,
  type SpeechSettings,
  type SpeechSettingsPatch,
} from "@nervekit/contracts/speech";
import {
  FieldRow,
  PageEmptyState,
  PageItem,
  ToggleRow,
} from "@nervekit/ui-kit/components/composites/page";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import ConfirmDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import { IconAction } from "@nervekit/ui-kit/components/composites/icon-action";
import SelectField from "@nervekit/ui-kit/components/composites/select-field";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { Progress } from "@nervekit/ui-kit/components/ui/progress";
import { Skeleton } from "@nervekit/ui-kit/components/ui/skeleton";
import * as Tooltip from "@nervekit/ui-kit/components/ui/tooltip";
import { SettingsSection } from "$lib/presentation/settings";
import {
  SPEED_CHOICES,
  VOICE_PREVIEW_ID,
  VOICE_PREVIEW_TEXT,
  effectiveVoice,
  engineAfterPacksChange,
  formatPackBytes,
  packProgress,
  packSource,
  packSummary,
  readAloudModelPack,
  readAloudSwitch,
  saveSpeechSettings,
  speechModelPacks,
  speechStatusLine,
  speedLabel,
  voiceChoices,
} from "../read-aloud-settings";
import type { ReadAloudSettingsController } from "../read-aloud-settings.svelte";
import { speechPlayer } from "../speech-player.svelte";

type Props = {
  /** Shared with the header switch (`ReadAloudPageActions`); started here. */
  controller: ReadAloudSettingsController;
  settingsDraft: Settings;
  onSettingsChange?: (
    patch: UpdateSettingsRequest,
    options?: { immediate?: boolean },
  ) => void;
};

let { controller, settingsDraft, onSettingsChange }: Props = $props();

onMount(() => {
  controller.start();
  return () => {
    controller.dispose();
    if (speechPlayer.isPlaying(VOICE_PREVIEW_ID)) speechPlayer.stop();
  };
});

// Older daemons may not send `speech` yet.
const speech = $derived<SpeechSettings>(
  settingsDraft.speech ?? defaultSpeechSettings,
);
const models = $derived(speechModelPacks(controller.packs));
const modelPack = $derived(readAloudModelPack(speech, controller.packs));
const toggle = $derived(readAloudSwitch(speech, modelPack));
const installed = $derived(modelPack?.status === "installed");
// Read aloud is on and can be used: the server only reads while it is.
const active = $derived(installed && speech.enabled);
const voiceItems = $derived(voiceChoices(modelPack?.voices ?? []));
const voice = $derived(effectiveVoice(speech, modelPack));
const speedItems = SPEED_CHOICES.map((value) => ({
  value: String(value),
  label: speedLabel(value),
}));
const previewing = $derived(speechPlayer.isPlaying(VOICE_PREVIEW_ID));
const previewLabel = $derived(
  !installed
    ? "Download the model to preview voices"
    : !active
      ? "Turn on read aloud to preview voices"
      : previewing
        ? "Stop preview"
        : "Preview voice",
);
let deleting = $state<PackState | undefined>();

function saveSpeech(patch: SpeechSettingsPatch): void {
  saveSpeechSettings(settingsDraft, onSettingsChange, patch);
}

// A newly installed model becomes the engine; a removed or unknown one stops being it.
$effect(() => {
  if (controller.loading) return;
  const next = engineAfterPacksChange(speech.engine, controller.packs);
  if (next !== undefined) saveSpeech({ engine: next });
});

function download(pack: PackState): void {
  void controller.download(pack.id, saveSpeech);
}

function confirmDelete(): void {
  const pack = deleting;
  deleting = undefined;
  if (!pack) return;
  if (speechPlayer.active) speechPlayer.stop();
  void controller.deleteModel(pack.id, saveSpeech);
}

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

{#if controller.errorMessage}
  <Callout layout="block" tone="destructive" text={controller.errorMessage} />
{/if}

{#if modelPack && toggle.needsDownload}
  <Callout
    layout="block"
    tone="info"
    icon={Download}
    text="Download the speech model to turn read aloud on."
  >
    {#snippet actions()}
      <Button
        variant="outline"
        size="sm"
        disabled={controller.downloading}
        onclick={() => download(modelPack)}>Download</Button
      >
    {/snippet}
  </Callout>
{/if}

<SettingsSection
  id="model"
  title="Model"
  description="Runs on this computer; nothing is sent anywhere."
  divided
>
  {#if controller.loading}
    <div class="px-3 py-2"><Skeleton class="h-10 w-full" /></div>
  {:else if models.length === 0}
    <PageEmptyState title="This version of Nerve offers no speech models." />
  {:else}
    {#each models as pack (pack.id)}
      {@const progress = packProgress(pack)}
      {@const source = packSource(pack)}
      <PageItem
        title={pack.title}
        icon={AudioLines}
        muted={pack.status !== "installed" && pack.status !== "failed"}
        problem={pack.status === "failed"
          ? `Download failed: ${pack.error ?? "unknown error"}`
          : undefined}
        problemAction={pack.status === "failed" && !controller.downloading
          ? { label: "Try again", onclick: () => download(pack) }
          : undefined}
      >
        {#snippet actions()}
          {#if pack.status === "not_installed"}
            <Button
              variant="outline"
              size="sm"
              disabled={controller.downloading}
              onclick={() => download(pack)}>Download</Button
            >
          {:else if pack.status === "downloading"}
            <Button
              variant="outline"
              size="sm"
              onclick={() =>
                void controller.cancelDownload(pack.id, saveSpeech)}
              >Cancel</Button
            >
          {:else if pack.status === "installed"}
            <IconAction
              icon={Trash2}
              label="Delete"
              tone="destructive"
              onclick={() => (deleting = pack)}
            />
          {/if}
        {/snippet}
        {#if pack.status !== "failed"}
          <p class="truncate text-caption text-muted-foreground">
            {packSummary(pack)}{#if source && pack.status !== "unsupported"}
              <!-- Block content is trimmed; the entity keeps the space. -->&nbsp;·
              <Tooltip.Provider delayDuration={300}>
                <Tooltip.Root>
                  <Tooltip.Trigger>
                    {#snippet child({ props })}
                      <a
                        {...props}
                        href={source.url}
                        target="_blank"
                        rel="noreferrer"
                        class="underline underline-offset-2 hover:text-foreground"
                        >{source.label}</a
                      >
                    {/snippet}
                  </Tooltip.Trigger>
                  <Tooltip.Content>{source.url}</Tooltip.Content>
                </Tooltip.Root>
              </Tooltip.Provider>
            {/if}
          </p>
        {/if}
        {#if progress !== undefined}
          <Progress
            class="mt-1.5"
            value={progress}
            aria-label={`${pack.title} download progress`}
          />
        {/if}
      </PageItem>
    {/each}
  {/if}
  {#snippet footer()}
    {#if active}
      <div class="flex min-h-control-sm items-center gap-2">
        <span>{speechStatusLine(controller.status)}</span>
        {#if controller.status?.state === "ready"}
          <Button
            variant="ghost"
            size="sm"
            onclick={() => void controller.unload()}>Unload</Button
          >
        {/if}
      </div>
    {/if}
  {/snippet}
</SettingsSection>

<SettingsSection
  id="playback"
  title="Playback"
  description="How reading sounds."
  info="Use the speaker button under a reply or at the bottom of a Markdown preview, or right-click either."
  divided
>
  <FieldRow label="Voice" layout="responsive">
    {#snippet control()}
      <div class="flex w-full min-w-0 items-center gap-1.5">
        <SelectField
          items={voiceItems}
          value={voice ?? ""}
          ariaLabel="Voice"
          disabled={voiceItems.length === 0}
          class="min-w-0 flex-1"
          onValueChange={setVoice}
        />
        <IconAction
          icon={previewing ? Square : Play}
          label={previewLabel}
          active={previewing}
          disabled={!active}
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
  <ToggleRow
    label="Highlight while reading"
    description="Marks the sentence being read."
    checked={speech.highlight}
    onCheckedChange={(highlight) => saveSpeech({ highlight })}
  />
</SettingsSection>

<ConfirmDialog
  open={!!deleting}
  title={deleting ? `Delete ${deleting.title}?` : "Delete the model?"}
  description={deleting?.diskBytes !== undefined
    ? `Read aloud turns off and ${formatPackBytes(deleting.diskBytes)} are freed. You can download it again later.`
    : "Read aloud turns off. You can download it again later."}
  confirmLabel="Delete"
  destructive
  onConfirm={confirmDelete}
  onOpenChange={(open) => {
    if (!open) deleting = undefined;
  }}
/>
