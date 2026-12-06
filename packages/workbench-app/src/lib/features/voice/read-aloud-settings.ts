import type { PackState, SpeechVoice } from "@nervekit/contracts/packs";
import {
  defaultSpeechSettings,
  type SpeechEngineSelection,
  type SpeechSettings,
  type SpeechSettingsPatch,
  type SpeechStatus,
} from "@nervekit/contracts/speech";
import {
  formatPackBytes,
  packDownloadingLine,
} from "$lib/presentation/packs/pack-display";

/** What the Settings preview says. */
export const VOICE_PREVIEW_TEXT =
  "Hello! This is how I sound when I read a reply aloud.";

/** The Settings preview's reading id, so the page can tell it is playing. */
export const VOICE_PREVIEW_ID = "voice-settings-preview";

export const SPEED_CHOICES = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2] as const;

export function speechModelPacks(packs: readonly PackState[]): PackState[] {
  return packs.filter((pack) => pack.kind === "speech-model");
}

/**
 * The model row's status line for each install state, without the source
 * (`PackSourceLink` shows that).
 */
export function packSummary(pack: PackState): string {
  switch (pack.status) {
    case "installed":
      return joinParts([
        pack.diskBytes !== undefined
          ? `Installed · ${formatPackBytes(pack.diskBytes)} on disk`
          : "Installed",
        pack.license,
      ]);
    case "downloading":
      return packDownloadingLine(pack);
    case "unsupported":
      return "Not available for this computer's system.";
    case "not_installed":
    case "failed":
      return joinParts([downloadSize(pack), pack.license]);
  }
}

function downloadSize(pack: PackState): string {
  const total = Math.max(pack.totalDownloadBytes, pack.downloadBytes);
  return total > pack.downloadBytes
    ? `${formatPackBytes(total)} with the speech runtime`
    : formatPackBytes(total);
}

function joinParts(parts: readonly (string | undefined)[]): string {
  return parts.filter(Boolean).join(" · ");
}

/**
 * The engine setting after the pack catalog changed: kept while its pack is
 * installed or downloading; otherwise the first installed speech model, or
 * `null` when there is none. An id the catalog does not know (an old or
 * hand-edited `ui.json`) is replaced the same way. Undefined means leave the
 * setting as it is (also while the catalog has not loaded).
 */
export function engineAfterPacksChange(
  engine: SpeechEngineSelection | null,
  packs: readonly PackState[],
): SpeechEngineSelection | null | undefined {
  const models = speechModelPacks(packs);
  if (models.length === 0) return undefined;
  const current = engine
    ? models.find((candidate) => candidate.id === engine.pack)
    : undefined;
  if (current?.status === "installed" || current?.status === "downloading")
    return undefined;
  const installed = models.find((pack) => pack.status === "installed");
  const next: SpeechEngineSelection | null = installed
    ? { kind: "local", pack: installed.id }
    : null;
  return next?.pack === engine?.pack ? undefined : next;
}

/**
 * The speech model the page manages: the engine's pack when the catalog has
 * it, else the first installed model, else the first model. Undefined only
 * when the catalog offers none (or has not loaded).
 */
export function readAloudModelPack(
  speech: SpeechSettings,
  packs: readonly PackState[],
): PackState | undefined {
  const models = speechModelPacks(packs);
  return (
    models.find((pack) => pack.id === speech.engine?.pack) ??
    models.find((pack) => pack.status === "installed") ??
    models[0]
  );
}

export type ReadAloudSwitch = {
  /** Shown as on: turned on with the model installed, or downloading it. */
  checked: boolean;
  /** Only an installed model lets the switch change. */
  disabled: boolean;
  /** The model still has to be downloaded (or the download failed). */
  needsDownload: boolean;
};

/**
 * The page header's switch. `enabled` is the user's intent: starting a
 * download turns it on so the feature works once the model is installed,
 * even if the page is closed meanwhile; it reads as on only while the model
 * is installed or downloading.
 */
export function readAloudSwitch(
  speech: SpeechSettings,
  pack: PackState | undefined,
): ReadAloudSwitch {
  const status = pack?.status;
  return {
    checked:
      speech.enabled && (status === "installed" || status === "downloading"),
    disabled: status !== "installed",
    needsDownload: status === "not_installed" || status === "failed",
  };
}

/** Saves a speech patch: updates the draft at once and saves immediately. */
export function saveSpeechSettings(
  settingsDraft: { speech?: SpeechSettings },
  onSettingsChange:
    | ((
        patch: { speech: SpeechSettingsPatch },
        options?: { immediate?: boolean },
      ) => void)
    | undefined,
  patch: SpeechSettingsPatch,
): void {
  const current = settingsDraft.speech ?? defaultSpeechSettings;
  settingsDraft.speech = { ...current, ...patch } as SpeechSettings;
  onSettingsChange?.({ speech: patch }, { immediate: true });
}

const LANGUAGE_NAMES: Record<string, string> = {
  "en-US": "American English",
  "en-GB": "British English",
};

export function languageName(language: string): string {
  return LANGUAGE_NAMES[language] ?? language;
}

export type VoiceChoice = { value: string; label: string; detail: string };

/** Voices grouped by language (in pack order), then by name. */
export function voiceChoices(voices: readonly SpeechVoice[]): VoiceChoice[] {
  const languages = [...new Set(voices.map((voice) => voice.language))];
  return languages.flatMap((language) =>
    voices
      .filter((voice) => voice.language === language)
      .toSorted((a, b) => a.label.localeCompare(b.label))
      .map((voice) => ({
        value: voice.id,
        label: voice.label,
        detail: [languageName(language), voice.gender]
          .filter(Boolean)
          .join(", "),
      })),
  );
}

/** The voice the reading uses: the setting when the pack has it, else the pack default. */
export function effectiveVoice(
  speech: SpeechSettings,
  pack: PackState | undefined,
): string | undefined {
  const voices = pack?.voices ?? [];
  if (speech.voice && voices.some((voice) => voice.id === speech.voice))
    return speech.voice;
  return pack?.defaultVoice ?? voices[0]?.id;
}

export function speedLabel(speed: number): string {
  return `${speed}×`;
}

/** The engine's load state, under the model while read aloud is on. */
export function speechStatusLine(status: SpeechStatus | undefined): string {
  switch (status?.state) {
    case undefined:
      return "Checking…";
    case "not_loaded":
      return "Not loaded · loads when a reply is read";
    case "loading":
      return "Loading model…";
    case "ready":
      return "Loaded · unloads after 5 idle minutes";
    case "failed":
      return status.reason
        ? `Could not load the model: ${status.reason}`
        : "Could not load the model.";
    case "unavailable":
      return status.reason ?? "Not available.";
  }
}
