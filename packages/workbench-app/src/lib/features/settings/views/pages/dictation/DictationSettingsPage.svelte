<!--
  Settings › App › Dictation body: one notice when the model in effect cannot
  be used yet, the model list (Automatic, ChatGPT, On this computer, with
  downloads and the local engine's status) and the hints. The feature switch
  is in the page header (`DictationPageActions`), sharing the controller.
-->
<script lang="ts">
import AudioLines from "@lucide/svelte/icons/audio-lines";
import Check from "@lucide/svelte/icons/check";
import CircleSlash from "@lucide/svelte/icons/circle-slash";
import Cloud from "@lucide/svelte/icons/cloud";
import Download from "@lucide/svelte/icons/download";
import KeyRound from "@lucide/svelte/icons/key-round";
import Laptop from "@lucide/svelte/icons/laptop";
import Trash2 from "@lucide/svelte/icons/trash-2";
import { onMount } from "svelte";
import type { PackState } from "@nervekit/contracts/packs";
import type {
  Settings,
  TranscriptionSettings,
} from "@nervekit/contracts/settings";
import {
  FieldRow,
  PageEmptyState,
  PageItem,
  PageList,
} from "@nervekit/ui-kit/components/composites/page";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import ConfirmDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import { GroupLabel } from "@nervekit/ui-kit/components/composites/group-label";
import { IconAction } from "@nervekit/ui-kit/components/composites/icon-action";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { Progress } from "@nervekit/ui-kit/components/ui/progress";
import * as RadioGroup from "@nervekit/ui-kit/components/ui/radio-group";
import { Skeleton } from "@nervekit/ui-kit/components/ui/skeleton";
import { Textarea } from "@nervekit/ui-kit/components/ui/textarea";
import { dictationStatus } from "$lib/application/dictation/dictation-status.svelte";
import { openSettingsPane } from "$lib/application/settings";
import {
  formatPackBytes,
  packProgress,
  PackSourceLink,
} from "$lib/presentation/packs";
import {
  HoverTip,
  SettingsInfoHint,
  SettingsSection,
} from "$lib/presentation/settings";
import type { SettingsChange } from "../settings-change";
import {
  automaticSummary,
  dictationNotice,
  effectiveModel,
  engineStatusLine,
  formatSettingLines,
  languageName,
  languagesHint,
  languagesLabel,
  languagesList,
  localModelPack,
  localModelName,
  localModelSummary,
  modelChoiceValue,
  modelFromChoice,
  parseLanguageLines,
  parseVocabularyLines,
  saveTranscriptionSettings,
  transcriptionModelOptions,
  transcriptionModelPacks,
  uncoveredLanguages,
  vocabularyHint,
} from "./dictation-settings";
import type {
  DictationErrorSubject,
  DictationSettingsController,
} from "./dictation-settings-controller.svelte";

type Props = {
  /** Shared with the header switch (`DictationPageActions`); started here. */
  controller: DictationSettingsController;
  settingsDraft: Settings;
  onSettingsChange?: SettingsChange;
  /** Whether the ChatGPT sign-in its models need is connected; undefined while unknown. */
  signedIn?: boolean;
};

let { controller, settingsDraft, onSettingsChange, signedIn }: Props = $props();

// The controller is started where it is created, so the header switch works on its own.
onMount(() => void dictationStatus.refresh());

const transcription = $derived(settingsDraft.transcription);
const localModels = $derived(transcriptionModelPacks(controller.packs));
const model = $derived(
  effectiveModel(transcription.model, dictationStatus.dictation),
);
const activePack = $derived(localModelPack(model, controller.packs));
const notice = $derived(dictationNotice(model, controller.packs, signedIn));
const engine = $derived(dictationStatus.engine);
const uncovered = $derived(
  uncoveredLanguages(transcription.languages, activePack),
);

/** Between status-line parts; an expression, because markup trims the spaces around a literal one. */
const separator = " · ";

function save(patch: Partial<TranscriptionSettings>): void {
  saveTranscriptionSettings(settingsDraft, onSettingsChange, patch);
}

function setModel(value: string): void {
  const next = modelFromChoice(value);
  if (next !== undefined) save({ model: next });
}

/** The model in effect is this pack (so cancelling or deleting it turns dictation off). */
function inEffect(pack: PackState): boolean {
  return activePack?.id === pack.id;
}

function download(pack: PackState): void {
  void controller.download(pack.id, save);
}

let deleting = $state<PackState | undefined>();

function confirmDelete(): void {
  const pack = deleting;
  deleting = undefined;
  if (pack) void controller.deleteModel(pack.id, inEffect(pack), save);
}

const errors = $derived(
  Object.entries(controller.errors) as [DictationErrorSubject, string][],
);

function initialLanguageText(): string {
  return formatSettingLines(settingsDraft.transcription.languages);
}

function initialVocabularyText(): string {
  return formatSettingLines(settingsDraft.transcription.vocabulary);
}

let languageText = $state(initialLanguageText());
let vocabularyText = $state(initialVocabularyText());
let languageError = $state<string>();
let vocabularyError = $state<string>();

const languagePlaceholder = "en\nfr\nzh-tw";
const vocabularyPlaceholder = "Nerve\nCodex CLI\nSvelte";

function sameValues(
  left: readonly string[],
  right: readonly string[],
): boolean {
  return (
    left.length === right.length &&
    left.every((value, index) => value === right[index])
  );
}

function saveLanguages(): void {
  const parsed = parseLanguageLines(languageText);
  if (!("values" in parsed)) {
    languageError = parsed.error;
    return;
  }
  languageError = undefined;
  languageText = formatSettingLines(parsed.values);
  if (sameValues(settingsDraft.transcription.languages, parsed.values)) return;
  settingsDraft.transcription.languages = parsed.values;
  onSettingsChange?.({ transcription: { languages: parsed.values } });
}

function saveVocabulary(): void {
  const parsed = parseVocabularyLines(vocabularyText);
  if (!("values" in parsed)) {
    vocabularyError = parsed.error;
    return;
  }
  vocabularyError = undefined;
  vocabularyText = formatSettingLines(parsed.values);
  if (sameValues(settingsDraft.transcription.vocabulary, parsed.values)) return;
  settingsDraft.transcription.vocabulary = parsed.values;
  onSettingsChange?.({ transcription: { vocabulary: parsed.values } });
}
</script>

{#each errors as [subject, text] (subject)}
  <Callout layout="block" tone="destructive" {text}>
    {#snippet actions()}
      <Button
        variant="ghost"
        size="sm"
        onclick={() => controller.dismissError(subject)}>Dismiss</Button
      >
    {/snippet}
  </Callout>
{/each}

{#if notice?.kind === "connect"}
  <Callout layout="block" tone="warning" icon={KeyRound} text={notice.text}>
    {#snippet actions()}
      <Button
        variant="outline"
        size="sm"
        onclick={() =>
          void openSettingsPane("providers", { section: "subscriptions" })}
        >Open Providers</Button
      >
    {/snippet}
  </Callout>
{:else if notice?.kind === "download"}
  {@const pack = notice.pack}
  <Callout layout="block" tone="info" icon={Download} text={notice.text}>
    {#snippet actions()}
      <Button
        variant="outline"
        size="sm"
        disabled={controller.downloading}
        onclick={() => download(pack)}>Download</Button
      >
    {/snippet}
  </Callout>
{:else if notice?.kind === "unsupported"}
  <Callout
    layout="block"
    tone="warning"
    icon={CircleSlash}
    text={notice.text}
  />
{/if}

<SettingsSection
  id="model"
  title="Model"
  description="ChatGPT models send your audio to OpenAI; models on this computer work offline."
  surface={false}
>
  <RadioGroup.Root
    value={modelChoiceValue(transcription.model)}
    onValueChange={setModel}
    aria-label="Dictation model"
    data-tour-id="setup-dictation-model"
    class="grid gap-3"
  >
    <PageList ariaLabel="Automatic">
      <PageItem
        title="Automatic"
        select={automaticRadio}
        summary={automaticSummary(
          transcription.model,
          dictationStatus.dictation,
          controller.packs,
        )}
      />
    </PageList>

    <div class="grid gap-1.5">
      <div class="flex min-w-0 items-center justify-between gap-3 px-0.5">
        <GroupLabel label="ChatGPT" icon={Cloud} />
        {#if signedIn}
          <span
            class="flex items-center gap-1 text-caption text-muted-foreground"
          >
            <Check class="size-3 text-success" aria-hidden="true" />Connected
          </span>
        {:else if signedIn === false}
          <span class="text-caption text-muted-foreground">Not connected</span>
        {/if}
      </div>
      <PageList ariaLabel="ChatGPT models">
        {#each transcriptionModelOptions as option (option.value)}
          {#snippet radio()}
            <RadioGroup.Item
              value={`chatgpt:${option.value}`}
              aria-label={option.label}
            />
          {/snippet}
          <PageItem
            title={option.label}
            select={radio}
            muted={signedIn === false}
            summary={option.detail}
          />
        {/each}
      </PageList>
    </div>

    <div class="grid gap-1.5">
      <div class="px-0.5">
        <GroupLabel label="On this computer" icon={Laptop} />
      </div>
      <PageList ariaLabel="Models on this computer">
        {#if controller.loading}
          <div class="px-3 py-2"><Skeleton class="h-10 w-full" /></div>
        {:else if localModels.length === 0}
          <PageEmptyState
            title="This version of Nerve offers no dictation models."
          />
        {:else}
          {#each localModels as pack (pack.id)}
            {@const progress = packProgress(pack)}
            {@const languages = pack.languages ?? []}
            {@const showEngine =
              inEffect(pack) &&
              pack.status === "installed" &&
              transcription.enabled}
            {#snippet radio()}
              <RadioGroup.Item
                value={`local:${pack.id}`}
                aria-label={localModelName(pack)}
                disabled={pack.status === "unsupported"}
              />
            {/snippet}
            <PageItem
              title={localModelName(pack)}
              select={radio}
              muted={pack.status === "unsupported"}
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
                      void controller.cancelDownload(
                        pack.id,
                        inEffect(pack),
                        save,
                      )}>Cancel</Button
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
                <p class="text-caption text-muted-foreground">
                  {#if languages.length > 1}<HoverTip
                      tip={languagesList(languages)}
                      >{languagesLabel(languages)}</HoverTip
                    >{:else if languages.length === 1}{languagesLabel(
                      languages,
                    )}{/if}{languages.length
                    ? separator
                    : ""}{localModelSummary(
                    pack,
                  )}{#if pack.source && pack.status !== "unsupported"}{separator}<PackSourceLink
                      {pack}
                    />{/if}
                </p>
              {/if}
              {#if progress !== undefined}
                <Progress
                  class="mt-1.5"
                  value={progress}
                  aria-label={`${pack.title} download progress`}
                />
              {/if}
              {#if showEngine}
                <div
                  class="flex min-h-control-sm items-center gap-2 text-caption text-muted-foreground"
                >
                  <AudioLines class="size-3 flex-none" aria-hidden="true" />
                  <span class="truncate">{engineStatusLine(engine)}</span>
                  {#if engine?.state === "ready"}
                    <Button
                      variant="ghost"
                      size="sm"
                      onclick={() => void controller.unload()}>Unload</Button
                    >
                  {/if}
                </div>
              {/if}
            </PageItem>
          {/each}
        {/if}
      </PageList>
    </div>
  </RadioGroup.Root>
</SettingsSection>

{#snippet automaticRadio()}
  <RadioGroup.Item value="auto" aria-label="Automatic" />
{/snippet}

<SettingsSection
  id="hints"
  title="Hints"
  description="Help the model recognize what you say."
  divided
>
  <FieldRow
    label="Languages"
    description="One language code per line, such as en or fr."
    htmlFor="transcription-languages"
    layout="stacked"
  >
    {#snippet badges()}
      <SettingsInfoHint label="About languages" text={languagesHint(model)} />
    {/snippet}
    <Textarea
      id="transcription-languages"
      aria-label="Expected transcription languages"
      aria-invalid={languageError ? "true" : undefined}
      placeholder={languagePlaceholder}
      class="min-h-24"
      bind:value={languageText}
      oninput={() => (languageError = undefined)}
      onblur={saveLanguages}
    />
    {#if languageError}
      <Callout layout="block" tone="destructive" text={languageError} />
    {:else if activePack && uncovered.length}
      <Callout
        layout="block"
        tone="warning"
        text={`${localModelName(activePack)} does not transcribe ${uncovered.map(languageName).join(", ")}. Choose a model that covers ${uncovered.length === 1 ? "it" : "them"}.`}
      />
    {/if}
  </FieldRow>

  <FieldRow
    label="Vocabulary"
    description="Names and terms you use, one per line."
    htmlFor="transcription-vocabulary"
    layout="stacked"
  >
    {#snippet badges()}
      <SettingsInfoHint label="About vocabulary" text={vocabularyHint(model)} />
    {/snippet}
    <Textarea
      id="transcription-vocabulary"
      aria-label="Custom transcription vocabulary"
      aria-invalid={vocabularyError ? "true" : undefined}
      placeholder={vocabularyPlaceholder}
      class="min-h-28"
      bind:value={vocabularyText}
      oninput={() => (vocabularyError = undefined)}
      onblur={saveVocabulary}
    />
    {#if vocabularyError}
      <Callout layout="block" tone="destructive" text={vocabularyError} />
    {/if}
  </FieldRow>
</SettingsSection>

<ConfirmDialog
  open={!!deleting}
  title={deleting ? `Delete ${localModelName(deleting)}?` : "Delete the model?"}
  description={[
    deleting && inEffect(deleting) ? "Dictation turns off." : undefined,
    deleting?.diskBytes !== undefined
      ? `${formatPackBytes(deleting.diskBytes)} are freed.`
      : undefined,
    "You can download it again later.",
  ]
    .filter(Boolean)
    .join(" ")}
  confirmLabel="Delete"
  destructive
  onConfirm={confirmDelete}
  onOpenChange={(open) => {
    if (!open) deleting = undefined;
  }}
/>
