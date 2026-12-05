import { z } from "zod";
import { packIdSchema } from "../packs/packs.js";
import {
  transcriptionModelSelectionSchema,
  type TranscriptionModel,
} from "../settings/settings.js";

export const AUDIO_TRANSCRIPTION_MAX_DURATION_MS = 8 * 60 * 1000;
export const AUDIO_TRANSCRIPTION_MAX_RETRIES = 3;

export const audioTranscriptionResponseSchema = z.object({
  text: z.string(),
});
export type AudioTranscriptionResponse = z.infer<
  typeof audioTranscriptionResponseSchema
>;

/** The best ChatGPT transcription model, used when Automatic resolves to ChatGPT. */
export const TRANSCRIPTION_BEST_CHATGPT_MODEL: TranscriptionModel =
  "gpt-4o-transcribe";
/** The best local model, used when Automatic resolves to this computer. */
export const TRANSCRIPTION_BEST_LOCAL_PACK = "parakeet-tdt-0.6b-v3";
/** The local model Automatic falls back to when the best one is not offered on this machine. */
export const TRANSCRIPTION_FALLBACK_LOCAL_PACK = "parakeet-tdt-110m-en";

/** Error codes of `POST /api/transcription/audio` that clients react to. */
export const TRANSCRIPTION_ERROR_CODES = {
  /** Dictation is switched off in Settings. */
  disabled: "DICTATION_DISABLED",
  /** The effective model cannot run: not installed, still downloading, ChatGPT not connected, unsupported machine. */
  notReady: "DICTATION_NOT_READY",
  /** The local model could not be loaded. */
  engineFailed: "DICTATION_ENGINE_FAILED",
  /** Another clip is being transcribed; retryable. */
  busy: "DICTATION_BUSY",
} as const;

export const dictationNotReadyReasonSchema = z.enum([
  /** `transcription.enabled` is false. */
  "off",
  "chatgpt_not_connected",
  "model_not_installed",
  "model_downloading",
  /** The effective local model has no build for this machine. */
  "unsupported_platform",
]);
export type DictationNotReadyReason = z.infer<
  typeof dictationNotReadyReasonSchema
>;

/**
 * Whether dictation can record and transcribe now, as every client sees it.
 * `model` is the model in effect: the explicit setting, or what Automatic
 * resolves to right now.
 */
export const dictationStateSchema = z.discriminatedUnion("ready", [
  z.object({
    ready: z.literal(true),
    model: transcriptionModelSelectionSchema,
  }),
  z.object({
    ready: z.literal(false),
    reason: dictationNotReadyReasonSchema,
    model: transcriptionModelSelectionSchema,
  }),
]);
export type DictationState = z.infer<typeof dictationStateSchema>;

export const transcriptionEngineStateSchema = z.enum([
  /** No local model is loaded (also when dictation uses ChatGPT or is off). */
  "idle",
  "loading",
  "ready",
  /** The last load failed; the next clip tries again. */
  "failed",
]);
export type TranscriptionEngineState = z.infer<
  typeof transcriptionEngineStateSchema
>;

/** Status of the local transcription engine. */
export const transcriptionEngineStatusSchema = z
  .object({
    state: transcriptionEngineStateSchema,
    /** The local model pack in effect, when there is one. */
    packId: packIdSchema.optional(),
    /** Why `failed`; user-facing. */
    reason: z.string().optional(),
  })
  .strict();
export type TranscriptionEngineStatus = z.infer<
  typeof transcriptionEngineStatusSchema
>;

export const transcriptionStatusSchema = z
  .object({
    dictation: dictationStateSchema,
    engine: transcriptionEngineStatusSchema,
  })
  .strict();
export type TranscriptionStatus = z.infer<typeof transcriptionStatusSchema>;

export const transcriptionChangedEventSchema = transcriptionStatusSchema;
export type TranscriptionChangedEvent = TranscriptionStatus;
