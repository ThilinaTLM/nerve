<script lang="ts">
import { FieldRow } from "@nervekit/ui-kit/components/composites/page";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import type { Settings, TranscriptionModel } from "$lib/api";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { openSettingsPane } from "$lib/application/settings";
import { SettingsInfoHint, SettingsSection } from "$lib/presentation/settings";
import SelectField from "@nervekit/ui-kit/components/composites/select-field";
import { Textarea } from "@nervekit/ui-kit/components/ui/textarea";
import type { SettingsChange } from "../settings-change";
import {
  formatSettingLines,
  parseLanguageLines,
  parseVocabularyLines,
  transcriptionModelOptions,
  usesStructuredTranscriptionContext,
} from "./dictation-settings";

type Props = {
  settingsDraft: Settings;
  onSettingsChange?: SettingsChange;
  /**
   * Whether the ChatGPT sign-in dictation needs is connected (the same check
   * that enables the composer microphone); undefined while unknown.
   */
  signedIn?: boolean;
};

let { settingsDraft, onSettingsChange, signedIn }: Props = $props();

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

const usesStructuredContext = $derived(
  usesStructuredTranscriptionContext(settingsDraft.transcription.model),
);

function sameValues(
  left: readonly string[],
  right: readonly string[],
): boolean {
  return (
    left.length === right.length &&
    left.every((value, index) => value === right[index])
  );
}

function setModel(value: string): void {
  const model = value as TranscriptionModel;
  settingsDraft.transcription.model = model;
  onSettingsChange?.({ transcription: { model } }, { immediate: true });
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

<SettingsSection
  id="dictation"
  title="Dictation"
  description="Audio is sent to OpenAI and transcribed through your ChatGPT sign-in."
  divided
>
  {#if signedIn === false}
    <div class="px-3 py-2">
      <Callout
        layout="block"
        tone="warning"
        text="Sign in to ChatGPT to use dictation."
      >
        {#snippet actions()}
          <Button
            variant="outline"
            size="sm"
            onclick={() =>
              void openSettingsPane("providers", { section: "subscriptions" })}
            >Sign in</Button
          >
        {/snippet}
      </Callout>
    </div>
  {/if}
  <FieldRow
    label="Model"
    description="The OpenAI model that turns speech into text."
    layout="responsive"
  >
    {#snippet control()}
      <SelectField
        items={transcriptionModelOptions}
        value={settingsDraft.transcription.model}
        ariaLabel="Transcription model"
        class="w-full max-w-full sm:w-64"
        onValueChange={setModel}
      />
    {/snippet}
  </FieldRow>
</SettingsSection>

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
      <SettingsInfoHint
        label="About languages"
        text={usesStructuredContext
          ? "GPT Transcribe takes these as language hints, so audio that mixes languages works too."
          : "This model receives these codes as part of its prompt."}
      />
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
    {/if}
  </FieldRow>

  <FieldRow
    label="Vocabulary"
    description="Names and terms you use, one per line."
    htmlFor="transcription-vocabulary"
    layout="stacked"
  >
    {#snippet badges()}
      <SettingsInfoHint
        label="About vocabulary"
        text={`${usesStructuredContext ? "GPT Transcribe takes these as keyword hints." : "This model receives these terms as preferred spellings in its prompt."} Add only terms you use: strong hints can make it hear words you did not say.`}
      />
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
