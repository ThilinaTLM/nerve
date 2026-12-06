import { AUDIO_TRANSCRIPTION_MAX_DURATION_MS } from "@nervekit/contracts/transcription";
import { ApplicationError } from "../../core/application-error.js";
import { wavDurationMs } from "./wav.js";
import type { TranscriptionAudio } from "./transcription-engine.js";

const MAX_AUDIO_BYTES = 25 * 1024 * 1024;

export type NormalizedAudioMime = {
  mimeType: string;
  extension: string;
};

export type AudioUpload = {
  data: Uint8Array;
  mimeType: string;
  durationMs?: number;
};

export function normalizeAudioMimeType(
  mimeType: string | undefined,
): NormalizedAudioMime | undefined {
  const normalized = (mimeType ?? "").split(";")[0]?.trim().toLowerCase();
  switch (normalized) {
    case "audio/webm":
      return { mimeType: "audio/webm", extension: "webm" };
    case "audio/mp4":
    case "audio/m4a":
    case "audio/x-m4a":
      return { mimeType: "audio/mp4", extension: "mp4" };
    case "audio/wav":
    case "audio/wave":
    case "audio/x-wav":
      return { mimeType: "audio/wav", extension: "wav" };
    case "audio/mpeg":
    case "audio/x-mpeg":
      return { mimeType: "audio/mpeg", extension: "mp3" };
    case "audio/mp3":
      return { mimeType: "audio/mp3", extension: "mp3" };
    case "audio/mpga":
      return { mimeType: "audio/mpga", extension: "mpga" };
    case "audio/ogg":
    case "audio/oga":
      return { mimeType: "audio/ogg", extension: "ogg" };
    case "audio/flac":
    case "audio/x-flac":
      return { mimeType: "audio/flac", extension: "flac" };
    default:
      return undefined;
  }
}

function estimateDurationMs(sizeBytes: number): number {
  return Math.max(1, Math.round((sizeBytes * 1000) / 50_000));
}

/** Checks an uploaded clip against the size, type and duration limits every model shares. */
export function validateAudioUpload(input: AudioUpload): TranscriptionAudio {
  if (input.data.byteLength === 0) {
    throw new ApplicationError(400, "EMPTY_AUDIO", "Audio upload is empty.");
  }
  if (input.data.byteLength > MAX_AUDIO_BYTES) {
    throw new ApplicationError(
      413,
      "AUDIO_TOO_LARGE",
      "Audio upload is larger than the 25 MB transcription limit.",
    );
  }
  const format = normalizeAudioMimeType(input.mimeType);
  if (!format) {
    throw new ApplicationError(
      400,
      "UNSUPPORTED_AUDIO_TYPE",
      `Unsupported audio MIME type: ${input.mimeType || "unknown"}.`,
    );
  }
  // A WAV states its own length; the client's figure and the size estimate are only for other formats.
  const durationMs =
    (format.extension === "wav" ? wavDurationMs(input.data) : undefined) ??
    input.durationMs ??
    estimateDurationMs(input.data.byteLength);
  if (durationMs > AUDIO_TRANSCRIPTION_MAX_DURATION_MS) {
    throw new ApplicationError(
      413,
      "AUDIO_DURATION_TOO_LONG",
      "Audio recordings are limited to 8 minutes.",
    );
  }
  return { data: input.data, format, durationMs };
}
