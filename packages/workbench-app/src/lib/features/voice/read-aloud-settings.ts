import type { PackState, SpeechVoice } from "@nervekit/contracts/packs";
import type {
  SpeechEngineSelection,
  SpeechSettings,
  SpeechStatus,
} from "@nervekit/contracts/speech";

/** What the Settings preview says. */
export const VOICE_PREVIEW_TEXT =
  "Hello! This is how I sound when I read a reply aloud.";

/** The Settings preview's reading id, so the page can tell it is playing. */
export const VOICE_PREVIEW_ID = "voice-settings-preview";

export const SPEED_CHOICES = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2] as const;

export function speechModelPacks(packs: readonly PackState[]): PackState[] {
  return packs.filter((pack) => pack.kind === "speech-model");
}

/** `103 MB`, `1.2 GB`, `512 KB`. */
export function formatPackBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  return `${Math.max(1, Math.round(bytes / 1e3))} KB`;
}

/** The model card's status line for each install state. */
export function packSummary(pack: PackState): string {
  switch (pack.status) {
    case "installed":
      return joinParts([
        pack.diskBytes !== undefined
          ? `Installed · ${formatPackBytes(pack.diskBytes)} on disk`
          : "Installed",
        pack.license,
        pack.source,
      ]);
    case "downloading": {
      const total = pack.totalDownloadBytes || pack.downloadBytes;
      const received = Math.min(pack.receivedBytes ?? 0, total);
      return `Downloading · ${formatPackBytes(received)} of ${formatPackBytes(total)}`;
    }
    case "unsupported":
      return "Not available for this computer's system.";
    case "not_installed":
    case "failed":
      return joinParts([downloadSize(pack), pack.license, pack.source]);
  }
}

function downloadSize(pack: PackState): string {
  const total = Math.max(pack.totalDownloadBytes, pack.downloadBytes);
  return total > pack.downloadBytes
    ? `${formatPackBytes(total)} with the speech runtime`
    : formatPackBytes(total);
}

/** Download progress in percent, while downloading. */
export function packProgress(pack: PackState): number | undefined {
  if (pack.status !== "downloading") return undefined;
  const total = pack.totalDownloadBytes || pack.downloadBytes;
  if (!total) return undefined;
  return Math.min(100, Math.round(((pack.receivedBytes ?? 0) / total) * 100));
}

function joinParts(parts: readonly (string | undefined)[]): string {
  return parts.filter(Boolean).join(" · ");
}

/**
 * The engine to select when none is: the first installed speech model. A
 * selected engine whose pack is gone is cleared (`null`). Undefined means
 * leave the setting as it is.
 */
export function engineAfterPacksChange(
  engine: SpeechEngineSelection | null,
  packs: readonly PackState[],
): SpeechEngineSelection | null | undefined {
  const models = speechModelPacks(packs);
  if (engine) {
    const pack = models.find((candidate) => candidate.id === engine.pack);
    return pack && pack.status !== "installed" && pack.status !== "downloading"
      ? null
      : undefined;
  }
  const installed = models.find((pack) => pack.status === "installed");
  return installed ? { kind: "local", pack: installed.id } : undefined;
}

/** The installed pack the engine setting points at. */
export function selectedModelPack(
  speech: SpeechSettings,
  packs: readonly PackState[],
): PackState | undefined {
  const id = speech.engine?.pack;
  return id
    ? packs.find((pack) => pack.id === id && pack.status === "installed")
    : undefined;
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

/** The engine status line under the playback settings. */
export function speechStatusLine(status: SpeechStatus | undefined): string {
  switch (status?.state) {
    case undefined:
      return "Checking…";
    case "not_loaded":
      return "Not loaded. The model loads when you first read a message.";
    case "loading":
      return "Loading model…";
    case "ready":
      return "Ready. The model unloads after 5 idle minutes.";
    case "failed":
      return status.reason
        ? `Could not load the model: ${status.reason}`
        : "Could not load the model.";
    case "unavailable":
      return status.reason ?? "Not available.";
  }
}
