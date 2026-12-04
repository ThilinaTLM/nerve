import { z } from "zod";
import { packIdSchema } from "../packs/packs.js";

/** Longest text one synthesize request accepts (characters). */
export const SPEECH_TEXT_MAX_CHARS = 20_000;
export const SPEECH_SPEED_MIN = 0.5;
export const SPEECH_SPEED_MAX = 2;

/** Tagged so other engine kinds (e.g. a user-run speech server) can be added. */
export const speechEngineSelectionSchema = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("local"), pack: packIdSchema }).strict(),
]);
export type SpeechEngineSelection = z.infer<typeof speechEngineSelectionSchema>;

const speechVoiceIdSchema = z.string().trim().min(1).max(64);
const speechSpeedSchema = z
  .number()
  .min(SPEECH_SPEED_MIN)
  .max(SPEECH_SPEED_MAX);

/** Read aloud settings, stored in `config/ui.json` next to `transcription`. */
export const speechSettingsSchema = z
  .object({
    /** On only while the model pack is installed; the app turns it on when a download finishes. */
    enabled: z.boolean(),
    engine: speechEngineSelectionSchema.nullable(),
    /** Engine voice id; null uses the pack's default voice. */
    voice: speechVoiceIdSchema.nullable(),
    speed: speechSpeedSchema,
    /** Highlight the sentence (or block) being read. Missing in older `ui.json` files: on. */
    highlight: z.boolean().default(true),
  })
  .strict();
export type SpeechSettings = z.infer<typeof speechSettingsSchema>;

export const defaultSpeechSettings: SpeechSettings = {
  enabled: false,
  engine: null,
  voice: null,
  speed: 1,
  highlight: true,
};

export const speechSettingsPatchSchema = z
  .object({
    enabled: z.boolean().optional(),
    engine: speechEngineSelectionSchema.nullable().optional(),
    voice: speechVoiceIdSchema.nullable().optional(),
    speed: speechSpeedSchema.optional(),
    highlight: z.boolean().optional(),
  })
  .strict();
export type SpeechSettingsPatch = z.infer<typeof speechSettingsPatchSchema>;

/** Body of `POST /api/speech/synthesize`. Text is already speakable (plain prose). */
export const speechSynthesizeRequestSchema = z
  .object({
    text: z.string().trim().min(1).max(SPEECH_TEXT_MAX_CHARS),
    /** Defaults to the settings voice, then the pack default. */
    voice: speechVoiceIdSchema.optional(),
    /** Defaults to the settings speed. */
    speed: speechSpeedSchema.optional(),
  })
  .strict();
export type SpeechSynthesizeRequest = z.infer<
  typeof speechSynthesizeRequestSchema
>;

export const speechEngineStateSchema = z.enum([
  /** Read aloud is off, no engine is selected, or its pack is not installed. */
  "unavailable",
  "not_loaded",
  "loading",
  "ready",
  /** The last load failed; the next request tries again. */
  "failed",
]);
export type SpeechEngineState = z.infer<typeof speechEngineStateSchema>;

export const speechStatusSchema = z
  .object({
    state: speechEngineStateSchema,
    packId: packIdSchema.optional(),
    /** Why `unavailable` or `failed`; user-facing. */
    reason: z.string().optional(),
  })
  .strict();
export type SpeechStatus = z.infer<typeof speechStatusSchema>;

export const speechChangedEventSchema = z.object({
  status: speechStatusSchema,
});
export type SpeechChangedEvent = z.infer<typeof speechChangedEventSchema>;
