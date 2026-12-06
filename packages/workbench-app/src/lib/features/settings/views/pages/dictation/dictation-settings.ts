import type { PackState } from "@nervekit/contracts/packs";
import type {
  Settings,
  TranscriptionModel,
  TranscriptionModelSelection,
  TranscriptionSettings,
  UpdateSettingsRequest,
} from "@nervekit/contracts/settings";
import type {
  DictationState,
  TranscriptionEngineStatus,
} from "@nervekit/contracts/transcription";
import {
  formatPackBytes,
  packDownloadingLine,
} from "$lib/presentation/packs/pack-display";

export type TranscriptionModelOption = {
  value: TranscriptionModel;
  label: string;
  detail: string;
};

export const transcriptionModelOptions: TranscriptionModelOption[] = [
  {
    value: "gpt-transcribe",
    label: "GPT Transcribe",
    detail: "Uses your language and vocabulary hints directly.",
  },
  {
    value: "gpt-4o-transcribe",
    label: "GPT-4o Transcribe",
    detail: "Accurate.",
  },
  {
    value: "gpt-4o-mini-transcribe",
    label: "GPT-4o mini Transcribe",
    detail: "Faster and cheaper.",
  },
];

/** How the local models differ, under their names. */
const LOCAL_MODEL_DETAILS: Record<string, string> = {
  "parakeet-tdt-110m-en": "Small and fast",
  "parakeet-tdt-0.6b-v3": "Most accurate",
};

/**
 * Memory a local model holds while loaded (measured; the catalog states it
 * in prose only), so users can weigh it before downloading.
 */
const LOCAL_MODEL_MEMORY: Record<string, string> = {
  "parakeet-tdt-110m-en": "~0.7\u00a0GB RAM while loaded",
  "parakeet-tdt-0.6b-v3": "~1.6\u00a0GB RAM while loaded",
};

/** A model row's name: the catalog title without its trailing "(…)" (languages are on the status line). */
export function localModelName(pack: PackState): string {
  return pack.title.replace(/\s*\([^)]*\)$/, "");
}

/**
 * The catalog from `packs.list`, except packs whose `packs.changed` arrived
 * after the list was requested: those keep the newer state already shown.
 */
export function mergePackList(
  listed: readonly PackState[],
  current: readonly PackState[],
  changedSince: ReadonlySet<string>,
): PackState[] {
  const newer = (id: string) =>
    changedSince.has(id) ? current.find((pack) => pack.id === id) : undefined;
  const merged = listed.map((pack) => newer(pack.id) ?? pack);
  const missing = current.filter(
    (pack) =>
      changedSince.has(pack.id) && !listed.some((item) => item.id === pack.id),
  );
  return [...merged, ...missing];
}

export function transcriptionModelPacks(
  packs: readonly PackState[],
): PackState[] {
  return packs.filter((pack) => pack.kind === "transcription-model");
}

export function usesStructuredTranscriptionContext(
  model: TranscriptionModelSelection | undefined,
): boolean {
  return model?.provider === "chatgpt" && model.id === "gpt-transcribe";
}

/** The radio value of a model choice; `auto` is Automatic (`null`). */
export function modelChoiceValue(
  model: TranscriptionModelSelection | null,
): string {
  if (!model) return "auto";
  return model.provider === "chatgpt"
    ? `chatgpt:${model.id}`
    : `local:${model.pack}`;
}

/** The model setting of a radio value; undefined for an unknown value. */
export function modelFromChoice(
  value: string,
): TranscriptionModelSelection | null | undefined {
  if (value === "auto") return null;
  const [provider, id] = [
    value.slice(0, value.indexOf(":")),
    value.slice(value.indexOf(":") + 1),
  ];
  if (provider === "local" && id) return { provider: "local", pack: id };
  const option = transcriptionModelOptions.find((item) => item.value === id);
  if (provider === "chatgpt" && option)
    return { provider: "chatgpt", id: option.value };
  return undefined;
}

/**
 * The model dictation uses: the setting, or for Automatic what the daemon
 * resolves it to right now (undefined until its status arrives).
 */
export function effectiveModel(
  setting: TranscriptionModelSelection | null,
  dictation: DictationState | undefined,
): TranscriptionModelSelection | undefined {
  return setting ?? dictation?.model;
}

export function modelLabel(
  model: TranscriptionModelSelection,
  packs: readonly PackState[],
): string {
  if (model.provider === "chatgpt")
    return (
      transcriptionModelOptions.find((option) => option.value === model.id)
        ?.label ?? model.id
    );
  const pack = packs.find((item) => item.id === model.pack);
  return pack ? localModelName(pack) : model.pack;
}

/**
 * Automatic's status line: what it resolves to now. The daemon reports only
 * the model in effect, so with another model chosen it stays generic.
 */
export function automaticSummary(
  setting: TranscriptionModelSelection | null,
  dictation: DictationState | undefined,
  packs: readonly PackState[],
): string {
  return dictation && !setting
    ? `Uses ${modelLabel(dictation.model, packs)} now`
    : "Picks the best model you can use";
}

/** The local model pack of `model`, when it is a local model the catalog has. */
export function localModelPack(
  model: TranscriptionModelSelection | undefined,
  packs: readonly PackState[],
): PackState | undefined {
  return model?.provider === "local"
    ? packs.find((pack) => pack.id === model.pack)
    : undefined;
}

/** Whether `model` can transcribe now: ChatGPT connected, or its pack installed. */
export function modelUsable(
  model: TranscriptionModelSelection | undefined,
  packs: readonly PackState[],
  chatGptConnected: boolean,
): boolean {
  if (!model) return false;
  if (model.provider === "chatgpt") return chatGptConnected;
  return localModelPack(model, packs)?.status === "installed";
}

export type DictationSwitch = { checked: boolean; disabled: boolean };

/**
 * The page header's switch. `enabled` is the user's intent; it reads as on
 * while the model in effect can be used or is downloading, and turns on only
 * when it can be used (Download turns it on by itself).
 */
export function dictationSwitch(
  transcription: Pick<TranscriptionSettings, "enabled">,
  model: TranscriptionModelSelection | undefined,
  packs: readonly PackState[],
  chatGptConnected: boolean,
): DictationSwitch {
  const usable = modelUsable(model, packs, chatGptConnected);
  const downloading = localModelPack(model, packs)?.status === "downloading";
  const checked = transcription.enabled && (usable || downloading);
  return { checked, disabled: !checked && !usable };
}

export type DictationNotice =
  | { kind: "connect"; text: string }
  | { kind: "download"; text: string; pack: PackState }
  | { kind: "unsupported"; text: string };

/** The one notice above the model list when the model in effect cannot be used yet. */
export function dictationNotice(
  model: TranscriptionModelSelection | undefined,
  packs: readonly PackState[],
  chatGptConnected: boolean | undefined,
): DictationNotice | undefined {
  if (model?.provider === "chatgpt")
    return chatGptConnected === false
      ? { kind: "connect", text: "Connect ChatGPT to use its models." }
      : undefined;
  const pack = localModelPack(model, packs);
  if (pack?.status === "not_installed" || pack?.status === "failed")
    return {
      kind: "download",
      text: `Download ${localModelName(pack)} to turn dictation on.`,
      pack,
    };
  if (pack?.status === "unsupported")
    return {
      kind: "unsupported",
      text: `${localModelName(pack)} is not available for this computer's system. Choose another model.`,
    };
  return undefined;
}

const languageDisplayNames = new Intl.DisplayNames(["en"], {
  type: "language",
});

export function languageName(code: string): string {
  try {
    return languageDisplayNames.of(code) ?? code;
  } catch {
    return code;
  }
}

/** `English`, or `25 languages` when a model has several. */
export function languagesLabel(languages: readonly string[]): string {
  return languages.length === 1
    ? languageName(languages[0])
    : `${languages.length} languages`;
}

/** Language names in alphabetical order, for a tooltip. */
export function languagesList(languages: readonly string[]): string {
  return languages
    .map(languageName)
    .toSorted((a, b) => a.localeCompare(b))
    .join(", ");
}

/** A local model row's status line, after its languages (without the source link). */
export function localModelSummary(pack: PackState): string {
  switch (pack.status) {
    case "installed":
      return joinParts([
        pack.diskBytes !== undefined
          ? `Installed · ${formatPackBytes(pack.diskBytes)}`
          : "Installed",
        LOCAL_MODEL_MEMORY[pack.id],
        noBreak(pack.license),
      ]);
    case "downloading":
      return packDownloadingLine(pack);
    case "unsupported":
      return "Not available for this computer's system";
    case "not_installed":
    case "failed":
      return joinParts([
        LOCAL_MODEL_DETAILS[pack.id],
        downloadSize(pack),
        LOCAL_MODEL_MEMORY[pack.id],
        noBreak(pack.license),
      ]);
  }
}

/** Keeps a licence id such as CC-BY-4.0 on one line when the status line wraps. */
function noBreak(text: string): string {
  return text.replaceAll("-", "\u2011");
}

function downloadSize(pack: PackState): string {
  const total = Math.max(pack.totalDownloadBytes, pack.downloadBytes);
  return total > pack.downloadBytes
    ? `${formatPackBytes(total)} with the runtime`
    : formatPackBytes(total);
}

function joinParts(parts: readonly (string | undefined)[]): string {
  return parts.filter(Boolean).join(" · ");
}

/** Chosen languages the local model in effect does not transcribe (`zh-tw` counts as `zh`). */
export function uncoveredLanguages(
  languages: readonly string[],
  pack: PackState | undefined,
): string[] {
  const covered = pack?.languages;
  if (!covered?.length) return [];
  return languages.filter(
    (language) => !covered.includes(language.split("-")[0]),
  );
}

/** How the model in effect uses the language hints. */
export function languagesHint(
  model: TranscriptionModelSelection | undefined,
): string {
  if (model?.provider === "local")
    return "Local models recognize the language by themselves; these codes only check that the model covers them.";
  return usesStructuredTranscriptionContext(model)
    ? "GPT Transcribe takes these as language hints, so audio that mixes languages works too."
    : "ChatGPT models receive these codes as part of their prompt.";
}

/** How the model in effect uses the vocabulary. */
export function vocabularyHint(
  model: TranscriptionModelSelection | undefined,
): string {
  if (model?.provider === "local")
    return "After transcribing, words that nearly match a term are replaced by it. Add only terms you use.";
  return `${usesStructuredTranscriptionContext(model) ? "GPT Transcribe takes these as keyword hints." : "ChatGPT models receive these terms as preferred spellings in their prompt."} Add only terms you use: strong hints can make it hear words you did not say.`;
}

/** The local engine's load state, on the row of the model in effect. */
export function engineStatusLine(
  engine: TranscriptionEngineStatus | undefined,
): string {
  switch (engine?.state) {
    case undefined:
      return "Checking…";
    case "idle":
      return "Not loaded · loads when you dictate";
    case "loading":
      return "Loading model…";
    case "ready":
      return "Loaded · unloads after 5 idle minutes";
    case "failed":
      return engine.reason
        ? `Could not load the model: ${engine.reason}`
        : "Could not load the model.";
  }
}

/** Saves a transcription patch: updates the draft at once and saves immediately. */
export function saveTranscriptionSettings(
  settingsDraft: Settings,
  onSettingsChange:
    | ((
        patch: UpdateSettingsRequest,
        options?: { immediate?: boolean },
      ) => void)
    | undefined,
  patch: Partial<TranscriptionSettings>,
): void {
  settingsDraft.transcription = { ...settingsDraft.transcription, ...patch };
  onSettingsChange?.({ transcription: patch }, { immediate: true });
}

export function formatSettingLines(values: readonly string[]): string {
  return values.join("\n");
}

type ParsedLines = { values: string[]; error?: undefined } | { error: string };

function nonEmptyLines(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

function unique(values: string[], key: (value: string) => string): string[] {
  const seen = new Set<string>();
  return values.filter((value) => {
    const normalized = key(value);
    if (seen.has(normalized)) return false;
    seen.add(normalized);
    return true;
  });
}

export function parseLanguageLines(value: string): ParsedLines {
  const values = unique(
    nonEmptyLines(value).map((language) => language.toLowerCase()),
    (language) => language,
  );
  if (values.length > 10) {
    return { error: "Enter no more than 10 expected languages." };
  }
  const invalid = values.find(
    (language) => !/^[a-z]{2,3}(?:-[a-z]{2})?$/.test(language),
  );
  if (invalid) {
    return {
      error: `“${invalid}” is not an ISO-style language code such as en, yue, or zh-tw.`,
    };
  }
  return { values };
}

export function parseVocabularyLines(value: string): ParsedLines {
  const values = unique(nonEmptyLines(value), (term) => term.toLowerCase());
  if (values.length > 50) {
    return { error: "Enter no more than 50 vocabulary terms." };
  }
  const invalid = values.find(
    (term) => term.length > 100 || /[<>\r\n]/.test(term),
  );
  if (invalid) {
    return {
      error:
        "Vocabulary terms must be 100 characters or fewer and cannot contain < or >.",
    };
  }
  return { values };
}
