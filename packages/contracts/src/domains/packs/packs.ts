import { z } from "zod";

/**
 * Packs are downloadable, versioned, verifiable content stored under
 * `<NERVE_HOME>/packs/<id>/<version>/` (model weights, inference runtimes).
 * The catalog ships with Nerve; nothing is fetched that a release did not pin.
 */

export const packIdSchema = z
  .string()
  .min(1)
  .max(64)
  .regex(/^[a-z0-9][a-z0-9.-]*$/);
export type PackId = z.infer<typeof packIdSchema>;

/** `${process.platform}-${process.arch}` of the daemon's machine. */
export const packPlatformSchema = z.enum([
  "linux-x64",
  "linux-arm64",
  "darwin-x64",
  "darwin-arm64",
  "win32-x64",
  "win32-arm64",
]);
export type PackPlatform = z.infer<typeof packPlatformSchema>;

export const packKindSchema = z.enum([
  "runtime",
  "speech-model",
  "transcription-model",
]);
export type PackKind = z.infer<typeof packKindSchema>;

const sha256Schema = z.string().regex(/^[a-f0-9]{64}$/);

/** A relative path inside a pack folder: no `..`, no absolute paths. */
export const packRelativePathSchema = z
  .string()
  .min(1)
  .max(256)
  .regex(/^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$/);

/**
 * One file of a pack. Without `extract`, `url` is the file itself and
 * `sha256`/`size` describe it. With `extract`, `url` is an archive
 * (`.tgz` or `.zip`) whose `sha256`/`size` are given, and only the archive
 * entry `extract.entry` is kept, written to `path`.
 */
export const packFileSchema = z
  .object({
    path: packRelativePathSchema,
    url: z.string().url(),
    sha256: sha256Schema,
    size: z.number().int().positive(),
    extract: z
      .object({
        format: z.enum(["tgz", "zip"]),
        entry: z.string().min(1).max(512),
      })
      .strict()
      .optional(),
  })
  .strict();
export type PackFile = z.infer<typeof packFileSchema>;

export const packVariantSchema = z
  .object({
    /** `any` for platform-independent content such as model weights. */
    platform: z.union([z.literal("any"), packPlatformSchema]),
    files: z.array(packFileSchema).min(1),
    /** Runtime packs only: the shared library (one of `files`) a native engine loads. */
    library: packRelativePathSchema.optional(),
  })
  .strict()
  .refine(
    (variant) =>
      !variant.library ||
      variant.files.some((file) => file.path === variant.library),
    { message: "library must be one of the variant's files" },
  );
export type PackVariant = z.infer<typeof packVariantSchema>;

export const speechVoiceSchema = z
  .object({
    /** Engine voice id, also the file name stem inside the pack. */
    id: z.string().min(1).max(64),
    label: z.string().min(1),
    /** BCP 47, e.g. `en-US`. */
    language: z.string().min(2).max(16),
    gender: z.enum(["female", "male"]).optional(),
  })
  .strict();
export type SpeechVoice = z.infer<typeof speechVoiceSchema>;

/** Pack folder paths of the files a Parakeet TDT model is made of, by role. */
export const transcriptionFilesSchema = z
  .object({
    encoder: packRelativePathSchema,
    decoderJoint: packRelativePathSchema,
    /** Turns samples into the log-mel features the encoder takes. */
    preprocessor: packRelativePathSchema,
    vocab: packRelativePathSchema,
  })
  .strict();
export type TranscriptionFiles = z.infer<typeof transcriptionFilesSchema>;

export const packDefinitionSchema = z
  .object({
    id: packIdSchema,
    kind: packKindSchema,
    version: z.string().min(1).max(64),
    title: z.string().min(1),
    description: z.string().min(1),
    /** Short license line shown before download, e.g. `Apache-2.0`. */
    license: z.string().min(1),
    /** Human-readable source, e.g. `huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX`. */
    source: z.string().min(1),
    /** Packs that must be installed first (installed together on download). */
    requires: z.array(packIdSchema),
    variants: z.array(packVariantSchema).min(1),
    /** Speech-model packs only. */
    speech: z
      .object({
        engine: z.literal("kokoro"),
        sampleRate: z.number().int().positive(),
        model: packRelativePathSchema,
        /** Folder holding `<voice id>.bin` style files. */
        voicesDir: packRelativePathSchema,
        voices: z.array(speechVoiceSchema).min(1),
        defaultVoice: z.string().min(1),
      })
      .strict()
      .optional(),
    /** Transcription-model packs only. */
    transcription: z
      .object({
        engine: z.literal("parakeet-tdt"),
        files: transcriptionFilesSchema,
        /** Languages the model transcribes, ISO 639-1 codes. */
        languages: z.array(z.string().min(2).max(8)).min(1),
      })
      .strict()
      .optional(),
  })
  .strict();
export type PackDefinition = z.infer<typeof packDefinitionSchema>;

/**
 * Written last into `packs/<id>/<version>/pack.json`; its presence is what
 * makes a pack installed.
 */
export const installedPackManifestSchema = z
  .object({
    id: packIdSchema,
    version: z.string().min(1),
    platform: z.union([z.literal("any"), packPlatformSchema]),
    installedAt: z.string().datetime(),
    files: z.array(
      z
        .object({
          path: packRelativePathSchema,
          sha256: sha256Schema,
          size: z.number().int().nonnegative(),
        })
        .strict(),
    ),
  })
  .strict();
export type InstalledPackManifest = z.infer<typeof installedPackManifestSchema>;

export const packInstallStatusSchema = z.enum([
  /** No variant for this machine's platform. */
  "unsupported",
  "not_installed",
  "downloading",
  "installed",
  /** The last install failed; `error` says why. Retrying is allowed. */
  "failed",
]);
export type PackInstallStatus = z.infer<typeof packInstallStatusSchema>;

/** What Settings shows for one catalog pack on this daemon. */
export const packStateSchema = z
  .object({
    id: packIdSchema,
    kind: packKindSchema,
    title: z.string(),
    description: z.string(),
    license: z.string(),
    source: z.string(),
    version: z.string(),
    requires: z.array(packIdSchema),
    status: packInstallStatusSchema,
    /** Download size of this pack's variant for this platform. */
    downloadBytes: z.number().int().nonnegative(),
    /** Download size including required packs not yet installed. */
    totalDownloadBytes: z.number().int().nonnegative(),
    /** While `downloading`: bytes received across this install. */
    receivedBytes: z.number().int().nonnegative().optional(),
    /** While `installed`: bytes on disk. */
    diskBytes: z.number().int().nonnegative().optional(),
    error: z.string().optional(),
    voices: z.array(speechVoiceSchema).optional(),
    defaultVoice: z.string().optional(),
    /** Transcription models: the languages it transcribes. */
    languages: z.array(z.string()).optional(),
  })
  .strict();
export type PackState = z.infer<typeof packStateSchema>;

export const packsChangedEventSchema = z.object({ pack: packStateSchema });
export type PacksChangedEvent = z.infer<typeof packsChangedEventSchema>;
