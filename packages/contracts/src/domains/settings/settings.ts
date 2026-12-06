import { agentProfileNameSchema } from "../agent-profiles/constants.js";
import {
  disabledToolListSchema,
  subagentToolNames,
} from "../tools/subagent-tools.js";
import { z } from "zod";
import { packIdSchema } from "../packs/packs.js";
import {
  defaultSpeechSettings,
  speechSettingsPatchSchema,
  speechSettingsSchema,
} from "../speech/speech.js";
import { applicationLogLevelSchema } from "../logs/logs.js";
import { modelSelectionSchema, thinkingLevelSchema } from "../models/models.js";
import {
  applicationSettingsPatchSchema,
  applicationSettingsSchema,
  defaultApplicationSettings,
} from "./application-configuration.js";
import { permissionRuleSetIdSchema } from "../permissions/permission-rule-sets.js";
import { permissionExceptionListSchema } from "../permissions/permissions.js";

/** The built-in themes, ordered by family for pickers. */
export const builtInColorThemeSchema = z.enum([
  "nerve-light",
  "nerve-dark",
  "melange-light",
  "melange-dark",
  "graphite",
  "indigo",
]);
export type BuiltInColorTheme = z.infer<typeof builtInColorThemeSchema>;

/** A theme contributed by an installed extension: `ext:<extension-id>/<theme-id>`. */
export type ExtensionColorTheme = `ext:${string}/${string}`;
export const extensionColorThemeSchema = z
  .string()
  .regex(
    /^ext:[a-z][a-z0-9]*(?:-[a-z0-9]+)*\/[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/,
    "must look like ext:<extension-id>/<theme-id>",
  )
  .max(140) as z.ZodType<ExtensionColorTheme>;

/** The client's single theme choice: a built-in id or an extension theme. */
export const colorThemeSchema = z.union([
  builtInColorThemeSchema,
  extensionColorThemeSchema,
]);
export type ColorTheme = BuiltInColorTheme | ExtensionColorTheme;
export const defaultColorTheme = "nerve-dark" satisfies ColorTheme;

export const extensionColorThemeId = (
  extensionId: string,
  themeId: string,
): ExtensionColorTheme => `ext:${extensionId}/${themeId}`;

/** Splits an extension theme id; `undefined` for built-ins and malformed values. */
export function parseExtensionColorTheme(
  theme: string,
): { extensionId: string; themeId: string } | undefined {
  if (!extensionColorThemeSchema.safeParse(theme).success) return undefined;
  const [extensionId, themeId] = theme.slice("ext:".length).split("/");
  return { extensionId: extensionId, themeId: themeId };
}

/**
 * Each theme is either light or dark; the kind drives the mode-dependent
 * globals (`.dark`, `color-scheme`) for the chosen theme.
 */
export type ColorThemeKind = "light" | "dark";
/** The kinds of the built-in themes. Extension themes declare theirs; see `resolveColorThemeKind`. */
export const colorThemeKind: Record<BuiltInColorTheme, ColorThemeKind> = {
  "nerve-light": "light",
  "nerve-dark": "dark",
  "melange-light": "light",
  "melange-dark": "dark",
  graphite: "dark",
  indigo: "dark",
};

/**
 * The kind of any theme. Built-ins use `colorThemeKind`; an extension theme's kind is known only
 * at runtime, so the caller passes `extensionKinds` (a lookup of loaded extension themes). An
 * extension theme that is not loaded falls back to the kind of `defaultColorTheme`.
 */
export function resolveColorThemeKind(
  theme: ColorTheme,
  extensionKinds?: (theme: ExtensionColorTheme) => ColorThemeKind | undefined,
): ColorThemeKind {
  if (theme in colorThemeKind)
    return colorThemeKind[theme as BuiltInColorTheme];
  return (
    extensionKinds?.(theme as ExtensionColorTheme) ??
    colorThemeKind[defaultColorTheme]
  );
}

export const headerTypeSchema = z.enum(["auto", "linux", "windows", "macos"]);
export type HeaderType = z.infer<typeof headerTypeSchema>;

/**
 * When prompt cache refreshes run: only while a run, async bash command or sub-agent is still
 * working, or also after a run settles or while it waits on a person. "off" is the effective
 * mode when warming is disabled.
 */
export const cacheWarmingModeSchema = z.enum(["off", "streaming", "idle"]);
export type CacheWarmingMode = z.infer<typeof cacheWarmingModeSchema>;
export interface CacheWarmingSettings {
  enabled: boolean;
  mode: Exclude<CacheWarmingMode, "off">;
}
export const defaultCacheWarmingSettings: CacheWarmingSettings = {
  enabled: true,
  mode: "streaming",
};
/** The mode the runtime applies: the chosen one, or "off" when disabled. Absent fields use defaults. */
export function effectiveCacheWarmingMode(
  settings?: Partial<CacheWarmingSettings>,
): CacheWarmingMode {
  const { enabled, mode } = { ...defaultCacheWarmingSettings, ...settings };
  return enabled ? mode : "off";
}

/**
 * How much recent tool output stays intact when older large tool output is replaced in model
 * context by a note naming its saved file. "off" is the effective mode when clearing is disabled.
 */
export const toolOutputClearingModeSchema = z.enum([
  "off",
  "conservative",
  "balanced",
  "aggressive",
]);
export type ToolOutputClearingMode = z.infer<
  typeof toolOutputClearingModeSchema
>;
export interface ToolOutputClearingSettings {
  enabled: boolean;
  mode: Exclude<ToolOutputClearingMode, "off">;
}
export const defaultToolOutputClearingSettings: ToolOutputClearingSettings = {
  enabled: false,
  mode: "balanced",
};
/** The mode the runtime applies: the chosen one, or "off" when disabled. Absent fields use defaults. */
export function effectiveToolOutputClearingMode(
  settings?: Partial<ToolOutputClearingSettings>,
): ToolOutputClearingMode {
  const { enabled, mode } = {
    ...defaultToolOutputClearingSettings,
    ...settings,
  };
  return enabled ? mode : "off";
}

const permissionSettingsSchema = z.object({
  exceptions: permissionExceptionListSchema,
});

const bashAutoPromotionSettingsSchema = z.object({
  enabled: z
    .boolean()
    .meta({ description: "Turn background promotion on or off." }),
  afterMs: z.number().int().positive().max(86_400_000).meta({
    description:
      "Milliseconds a command runs in the foreground before it is moved to the background.",
  }),
});

export const pythonExecToolSettingsSchema = z
  .object({
    interpreterPath: z
      .string()
      .trim()
      .min(1)
      .meta({
        description:
          "Absolute path of the Python interpreter. Omit to use the default interpreter.",
      })
      .optional(),
  })
  .strict();
export type PythonExecToolSettings = z.infer<
  typeof pythonExecToolSettingsSchema
>;
export const planPresentToolSettingsSchema = z
  .object({
    approvalProfile: agentProfileNameSchema.meta({
      description:
        "Name of the lead agent profile that applies when the user approves a plan.",
    }),
  })
  .strict();
export type PlanPresentToolSettings = z.infer<
  typeof planPresentToolSettingsSchema
>;

export const bashToolSettingsSchema = z.object({
  shellPath: z
    .string()
    .trim()
    .min(1)
    .meta({
      description:
        "Absolute path of the shell that runs commands. Omit for the default shell.",
    })
    .optional(),
  autoPromotion: bashAutoPromotionSettingsSchema.meta({
    description:
      "Moves a foreground command that runs too long to the background instead of blocking the agent.",
  }),
  maxTimeoutMs: z
    .number()
    .int()
    .min(1000)
    .max(3_600_000)
    .meta({
      description:
        "Longest time in milliseconds a command may run (1000-3600000). Default 900000.",
    })
    .default(900_000),
});

export type BashToolSettings = z.infer<typeof bashToolSettingsSchema>;

/**
 * Settings of the former core `explain_image` tool (now the Image explanation
 * extension). Only the released 0002 migration step still validates them.
 */
export const imageExplanationToolSettingsSchema = z.object({
  model: modelSelectionSchema.optional(),
  thinkingLevel: thinkingLevelSchema,
});

const toolSettingsSchema = z.object({
  disabled: disabledToolListSchema,
  bash: bashToolSettingsSchema,
  pythonExec: pythonExecToolSettingsSchema,
  planPresent: planPresentToolSettingsSchema,
});

export const compactionProfileSchema = z.enum([
  "aggressive",
  "balanced",
  "conservative",
  "custom",
]);
export type CompactionProfile = z.infer<typeof compactionProfileSchema>;

export const notificationToneSchema = z.enum([
  "none",
  "bell",
  "chime",
  "click",
  "pop",
  "success",
  "alert",
  "ping",
  "pulse",
  "ripple",
  "sparkle",
  "knock",
  "signal",
]);
export type NotificationTone = z.infer<typeof notificationToneSchema>;

export const defaultNotificationEventSounds = {
  question: "bell",
  planReview: "chime",
  approval: "bell",
  completed: "success",
  failed: "alert",
} as const satisfies Record<string, NotificationTone>;

const notificationEventSoundSettingsSchema = z.object({
  question: notificationToneSchema,
  planReview: notificationToneSchema,
  approval: notificationToneSchema,
  completed: notificationToneSchema,
  failed: notificationToneSchema,
});

/** Bounds of the absolute compaction trigger; the minimum leaves room for the summary and retained tokens. */
export const COMPACTION_TRIGGER_TOKEN_LIMIT_MIN = 20_000;
export const COMPACTION_TRIGGER_TOKEN_LIMIT_MAX = 10_000_000;
/** Absolute token count that triggers compaction even below the percent; `null` means no limit. */
export const compactionTriggerTokenLimitSchema = z
  .number()
  .int()
  .min(COMPACTION_TRIGGER_TOKEN_LIMIT_MIN)
  .max(COMPACTION_TRIGGER_TOKEN_LIMIT_MAX)
  .nullable();

export const autoCompactionSettingsSchema = z
  .object({
    auto: z.boolean(),
    profile: compactionProfileSchema,
    customTriggerPercent: z.number().int().min(60).max(90),
    // Optional: configurations written before the limit existed omit it (= no limit).
    triggerTokenLimit: compactionTriggerTokenLimitSchema.optional(),
  })
  .strict();

export type AutoCompactionSettings = z.infer<
  typeof autoCompactionSettingsSchema
>;

export const transcriptionModelSchema = z.enum([
  "gpt-transcribe",
  "gpt-4o-transcribe",
  "gpt-4o-mini-transcribe",
]);
export type TranscriptionModel = z.infer<typeof transcriptionModelSchema>;

const transcriptionLanguageSchema = z
  .string()
  .trim()
  .regex(/^[a-z]{2,3}(?:-[a-z]{2})?$/);
const transcriptionVocabularyTermSchema = z
  .string()
  .trim()
  .min(1)
  .max(100)
  .regex(/^[^<>\r\n]+$/);

/**
 * The model dictation uses, tagged by provider so more providers can be added.
 * Null in settings means Automatic: the server picks (see `transcription.ts`).
 */
export const transcriptionModelSelectionSchema = z.discriminatedUnion(
  "provider",
  [
    z
      .object({
        provider: z.literal("chatgpt"),
        id: transcriptionModelSchema,
      })
      .strict(),
    z.object({ provider: z.literal("local"), pack: packIdSchema }).strict(),
  ],
);
export type TranscriptionModelSelection = z.infer<
  typeof transcriptionModelSelectionSchema
>;

export const transcriptionSettingsSchema = z.object({
  /** The user wants dictation. Off by default; dictation also needs a usable model. */
  enabled: z.boolean(),
  model: transcriptionModelSelectionSchema.nullable(),
  languages: z.array(transcriptionLanguageSchema).max(10),
  vocabulary: z.array(transcriptionVocabularyTermSchema).max(50),
});
export type TranscriptionSettings = z.infer<typeof transcriptionSettingsSchema>;

export const conversationTitlesSettingsSchema = z.object({
  enabled: z.boolean(),
  model: modelSelectionSchema.nullable(),
});
export type ConversationTitlesSettings = z.infer<
  typeof conversationTitlesSettingsSchema
>;

export const settingsSchema = z.object({
  defaultAgentProfile: agentProfileNameSchema.optional(),
  defaultPermissionRuleSetId: permissionRuleSetIdSchema,
  defaultModel: modelSelectionSchema.optional(),
  defaultThinkingLevel: thinkingLevelSchema,
  application: applicationSettingsSchema,
  ui: z.object({
    zoomLevel: z.number().int().min(-8).max(8),
  }),
  desktop: z.object({
    closeToTray: z.boolean(),
    headerType: headerTypeSchema,
  }),
  notifications: z.object({
    systemEnabled: z.boolean(),
    soundsEnabled: z.boolean(),
    events: notificationEventSoundSettingsSchema,
  }),
  conversationTitles: conversationTitlesSettingsSchema.default({
    enabled: false,
    model: null,
  }),
  transcription: transcriptionSettingsSchema,
  speech: speechSettingsSchema.default(defaultSpeechSettings),
  compaction: autoCompactionSettingsSchema,
  logging: z.object({
    level: applicationLogLevelSchema,
    retentionDays: z.number().int().positive(),
    maxBufferedLogs: z.number().int().positive(),
  }),
  retry: z.object({
    enabled: z.boolean(),
    maxRetries: z.number().int().nonnegative(),
    baseDelayMs: z.number().int().positive(),
  }),
  permissions: permissionSettingsSchema,
  tools: toolSettingsSchema,
  skills: z.object({
    disabled: z.array(z.string().min(1)),
    nerve: z.object({ enabled: z.array(z.string().min(1)) }),
    agentBrowser: z.object({ enabled: z.array(z.string().min(1)) }),
  }),
  scopedModels: z.array(modelSelectionSchema),
});
export type Settings = z.infer<typeof settingsSchema>;

export const defaultSettings: Settings = {
  defaultPermissionRuleSetId: "autonomous",
  defaultThinkingLevel: "off",
  application: defaultApplicationSettings,
  ui: {
    zoomLevel: 0,
  },
  desktop: {
    closeToTray: false,
    headerType: "auto",
  },
  notifications: {
    systemEnabled: true,
    soundsEnabled: true,
    events: defaultNotificationEventSounds,
  },
  conversationTitles: { enabled: false, model: null },
  transcription: {
    enabled: false,
    model: null,
    languages: [],
    vocabulary: [],
  },
  speech: defaultSpeechSettings,
  compaction: {
    auto: true,
    profile: "balanced",
    customTriggerPercent: 80,
    triggerTokenLimit: null,
  },
  logging: {
    level: "info",
    retentionDays: 14,
    maxBufferedLogs: 2000,
  },
  retry: {
    enabled: true,
    maxRetries: 3,
    baseDelayMs: 2000,
  },
  permissions: { exceptions: [] },
  tools: {
    disabled: ["plan_present", ...subagentToolNames],
    bash: {
      autoPromotion: { enabled: true, afterMs: 120_000 },
      maxTimeoutMs: 900_000,
    },
    pythonExec: {},
    planPresent: { approvalProfile: "coding" },
  },
  skills: {
    disabled: [],
    nerve: { enabled: [] },
    agentBrowser: { enabled: [] },
  },
  scopedModels: [],
};

export const updateSettingsRequestSchema = z.strictObject({
  conversationTitles: conversationTitlesSettingsSchema.optional(),
  application: applicationSettingsPatchSchema.optional(),
  ui: z
    .object({
      zoomLevel: z.number().int().min(-8).max(8).optional(),
    })
    .optional(),
  desktop: z
    .object({
      closeToTray: z.boolean().optional(),
      headerType: headerTypeSchema.optional(),
    })
    .optional(),
  notifications: z
    .object({
      systemEnabled: z.boolean().optional(),
      soundsEnabled: z.boolean().optional(),
      events: z
        .object({
          question: notificationToneSchema.optional(),
          planReview: notificationToneSchema.optional(),
          approval: notificationToneSchema.optional(),
          completed: notificationToneSchema.optional(),
          failed: notificationToneSchema.optional(),
        })
        .optional(),
    })
    .optional(),
  transcription: z
    .object({
      enabled: z.boolean().optional(),
      model: transcriptionModelSelectionSchema.nullable().optional(),
      languages: z.array(transcriptionLanguageSchema).max(10).optional(),
      vocabulary: z.array(transcriptionVocabularyTermSchema).max(50).optional(),
    })
    .optional(),
  speech: speechSettingsPatchSchema.optional(),
  logging: z
    .object({
      level: applicationLogLevelSchema.optional(),
      retentionDays: z.number().int().positive().optional(),
      maxBufferedLogs: z.number().int().positive().optional(),
    })
    .optional(),
  permissions: z
    .object({
      exceptions: permissionExceptionListSchema.optional(),
    })
    .optional(),
});
export type UpdateSettingsRequest = z.infer<typeof updateSettingsRequestSchema>;

export const TITLE_TEST_PROMPT =
  "Can you look at why the websocket reconnect backoff never resets after a successful reconnect?";
export const titleTestResultSchema = z.discriminatedUnion("category", [
  z.object({
    category: z.literal("success"),
    title: z.string(),
    latencyMs: z.number(),
  }),
  z.object({
    category: z.enum([
      "timeout",
      "auth",
      "rate limit",
      "invalid output",
      "unavailable",
    ]),
  }),
]);
export type TitleTestResult = z.infer<typeof titleTestResultSchema>;
