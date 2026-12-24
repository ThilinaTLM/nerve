import { z } from "zod";
import { agentProjectionSnapshotSchema } from "../tools/tool-agent-projection.js";
import { toolExecutionResultSchema } from "../tools/tool-results.js";
import { systemNoticeSchema } from "./input.js";
import {
  interactionResolutionSchema,
  supervisionSchema,
  toolCallOriginSchema,
} from "./tool-call.js";

// Pi's content shapes, including opaque signatures needed for provider continuity.
export const textContentSchema = z.object({
  type: z.literal("text"),
  text: z.string(),
  textSignature: z.string().optional(),
});
export const imageContentSchema = z.object({
  type: z.literal("image"),
  data: z.string(),
  mimeType: z.string(),
});
export const thinkingContentSchema = z.object({
  type: z.literal("thinking"),
  thinking: z.string(),
  thinkingSignature: z.string().optional(),
  redacted: z.boolean().optional(),
});
export const toolCallContentSchema = z.object({
  type: z.literal("toolCall"),
  id: z.string(),
  name: z.string(),
  arguments: z.record(z.string(), z.json()),
  /** Set when the provider's argument text could not be parsed; includes the raw text. */
  argumentsError: z.string().optional(),
  thoughtSignature: z.string().optional(),
  namespace: z.string().optional(),
});
export const assistantContentSchema = z.discriminatedUnion("type", [
  textContentSchema,
  thinkingContentSchema,
  toolCallContentSchema,
]);
export const modelContentSchema = z.array(
  z.discriminatedUnion("type", [textContentSchema, imageContentSchema]),
);
export const agentProjectionSchema = z.array(
  z.discriminatedUnion("type", [
    textContentSchema,
    z.object({
      type: z.literal("image"),
      assetId: z.string(),
      mimeType: z.string(),
    }),
  ]),
);
// Stored results and UI details reference image assets; executors still return bytes.
export const storedToolResultSchema = toolExecutionResultSchema.extend({
  contentBlocks: z
    .array(
      z.union([
        textContentSchema,
        z.object({
          type: z.literal("image"),
          assetId: z.string(),
          mimeType: z.string(),
          byteLength: z.number().nonnegative().optional(),
        }),
      ]),
    )
    .optional(),
});
export type StoredToolResult = z.infer<typeof storedToolResultSchema>;
export const toolUserProjectionSchema = z.object({
  argsPreview: z.json(),
  resultPreview: z.json(),
  previewOverflow: z
    .object({
      hidden: z.number().nonnegative(),
      noun: z.string(),
      direction: z.enum(["head", "tail", "mixed"]).optional(),
    })
    .optional(),
});
export type AgentProjection = z.infer<typeof agentProjectionSchema>;
export type ToolUserProjection = z.infer<typeof toolUserProjectionSchema>;
export const usageSchema = z.object({
  input: z.number(),
  output: z.number(),
  cacheRead: z.number(),
  cacheWrite: z.number(),
  cacheWrite1h: z.number().optional(),
  reasoning: z.number().optional(),
  totalTokens: z.number(),
  cost: z.object({
    input: z.number(),
    output: z.number(),
    cacheRead: z.number(),
    cacheWrite: z.number(),
    total: z.number(),
  }),
});
export const userMessagePayloadSchema = z.object({
  text: z.string(),
  originalText: z.string(),
  /** Original queue acceptance time; absent on events written before this field existed. */
  acceptedAt: z.string().datetime().optional(),
  source: z.enum(["user", "parent_conversation"]),
  senderConversationId: z.string().nullable(),
});
export const assistantMessagePayloadSchema = z.object({
  content: z.array(assistantContentSchema),
  usage: usageSchema,
  stopReason: z.enum([
    "pending",
    "stop",
    "length",
    "toolUse",
    "error",
    "aborted",
    "deferred",
  ]),
  api: z.string(),
  provider: z.string(),
  model: z.string(),
  errorMessage: z.string().optional(),
  responseModel: z.string().optional(),
  responseId: z.string().optional(),
  providerThinkingLevel: z.string().optional(),
  rawStopReason: z.string().optional(),
});
export const executionTransitionSchema = z.enum([
  "started",
  "waiting",
  "retrying",
  "completed",
  "failed",
  "cancelled",
  "interrupted",
]);
const executionDetails = {
  retry: z
    .object({
      attempt: z.number().int().positive(),
      maxAttempts: z.number().int().positive(),
      delayMs: z.number().nonnegative(),
      exhausted: z.boolean().optional(),
      error: z.string(),
    })
    .optional(),
  waiting: z
    .object({
      toolCallId: z.string().optional(),
      childConversationId: z.string().optional(),
    })
    .optional(),
  failure: z
    .object({ message: z.string(), category: z.string().optional() })
    .optional(),
};
export const executionStatePayloadSchema = z.discriminatedUnion("transition", [
  z.object({
    subtype: z.literal("execution_state"),
    transition: z.literal("started"),
    ...executionDetails,
  }),
  z.object({
    subtype: z.literal("execution_state"),
    transition: z.enum([
      "waiting",
      "retrying",
      "completed",
      "failed",
      "cancelled",
      "interrupted",
    ]),
    executionId: z.string(),
    ...executionDetails,
  }),
]);
/** Heads a forked conversation; `text` is what the model reads. */
export const forkNoticePayloadSchema = z.object({
  subtype: z.literal("fork"),
  sourceConversationId: z.string(),
  sourceTitle: z.string(),
  /** Sub-agents of the source spawned on the copied path; not carried over. */
  subagents: z.array(z.string()),
  text: z.string(),
});
/** A prompt cache refresh sent during a pause; recorded for cost only, never shown to the model or user. */
export const cacheWarmPayloadSchema = z.object({
  subtype: z.literal("cache_warm"),
  usage: usageSchema,
  api: z.string(),
  provider: z.string(),
  model: z.string(),
});
export const systemEventPayloadSchema = z.discriminatedUnion("subtype", [
  ...systemNoticeSchema.options,
  executionStatePayloadSchema,
  forkNoticePayloadSchema,
  cacheWarmPayloadSchema,
]);
export const toolCallOutcomeSchema = z.enum([
  "completed",
  "failed",
  "denied",
  "cancelled",
  "indeterminate",
]);
export const toolCallResponsePayloadSchema = z.object({
  toolCallId: z.string(),
  providerCallId: z.string().nullable(),
  toolName: z.string(),
  arguments: z.record(z.string(), z.json()),
  origin: toolCallOriginSchema,
  assistantEventId: z.string().nullable(),
  contentIndex: z.number().int().nonnegative().nullable(),
  outcome: toolCallOutcomeSchema,
  startedAt: z.string().datetime().optional(),
  agentProjection: agentProjectionSchema,
  /** How the agent projection was derived; absent on events recorded before it was kept. */
  agentProjectionSnapshot: agentProjectionSnapshotSchema.optional(),
  userProjection: toolUserProjectionSchema,
  supervision: supervisionSchema.nullable(),
  interactionResolution: interactionResolutionSchema.nullable(),
  resolutionRequestId: z.string().nullable(),
  assetIds: z.array(z.string()),
});
export const compactionPayloadSchema = z.object({
  summary: z.string(),
  firstKeptEventId: z.string().nullable(),
  tokensBefore: z.number().int().nonnegative(),
  details: z.json().nullable(),
});
export const llmRepresentationSchema = z.enum([
  "none",
  "user",
  "assistant",
  "tool_result",
]);
export const conversationEventTypeSchema = z.enum([
  "user_message",
  "assistant_message",
  "system_event",
  "tool_call_response",
  "compaction",
]);
const eventFields = {
  id: z.string(),
  conversationId: z.string(),
  sequence: z.number().int().positive(),
  previousEventId: z.string().nullable(),
  turnId: z.string().nullable(),
  inputId: z.string().nullable(),
  createdAt: z.string().datetime(),
};
export const conversationEventSchema = z
  .discriminatedUnion("type", [
    z.object({
      ...eventFields,
      type: z.literal("user_message"),
      llmRepresentation: z.literal("user"),
      payload: userMessagePayloadSchema,
    }),
    z.object({
      ...eventFields,
      type: z.literal("assistant_message"),
      llmRepresentation: z.literal("assistant"),
      payload: assistantMessagePayloadSchema,
    }),
    z.object({
      ...eventFields,
      type: z.literal("system_event"),
      llmRepresentation: z.enum(["none", "user"]),
      payload: systemEventPayloadSchema,
    }),
    z.object({
      ...eventFields,
      type: z.literal("tool_call_response"),
      llmRepresentation: llmRepresentationSchema,
      payload: toolCallResponsePayloadSchema,
    }),
    z.object({
      ...eventFields,
      type: z.literal("compaction"),
      llmRepresentation: z.literal("user"),
      payload: compactionPayloadSchema,
    }),
  ])
  .superRefine((event, ctx) => {
    if (
      event.type === "tool_call_response" &&
      (event.payload.origin === "model"
        ? event.llmRepresentation !== "tool_result"
        : !["user", "none"].includes(event.llmRepresentation))
    )
      ctx.addIssue({
        code: "custom",
        message: "Tool response representation contradicts its origin",
      });
    if (event.type === "tool_call_response") {
      const p = event.payload;
      const modelReference =
        p.providerCallId !== null &&
        p.assistantEventId !== null &&
        p.contentIndex !== null;
      const userReference =
        p.providerCallId === null &&
        p.assistantEventId === null &&
        p.contentIndex === null;
      if (p.origin === "model" ? !modelReference : !userReference)
        ctx.addIssue({
          code: "custom",
          message: "Tool-response references contradict its origin",
        });
    }
    if (
      event.type === "system_event" &&
      (event.payload.subtype === "execution_state" ||
        event.payload.subtype === "cache_warm") &&
      event.llmRepresentation !== "none"
    )
      ctx.addIssue({
        code: "custom",
        message: "Execution facts cannot contribute to context",
      });
  });
export const eventTreeNodeSchema = z.object({
  id: z.string(),
  previousEventId: z.string().nullable(),
  type: conversationEventTypeSchema,
  /** The message as the user wrote it, or the agent's without thinking; empty for other events. */
  text: z.string(),
  /** Tool calls the agent made in this message. */
  toolCalls: z.number().int().nonnegative(),
  createdAt: z.string().datetime(),
});
export type AssistantContent = z.infer<typeof assistantContentSchema>;
export type ModelContent = z.infer<typeof modelContentSchema>;
export type Usage = z.infer<typeof usageSchema>;
export type UserMessagePayload = z.infer<typeof userMessagePayloadSchema>;
export type AssistantMessagePayload = z.infer<
  typeof assistantMessagePayloadSchema
>;
export type ExecutionTransition = z.infer<typeof executionTransitionSchema>;
export type ExecutionStatePayload = z.infer<typeof executionStatePayloadSchema>;
export type SystemEventPayload = z.infer<typeof systemEventPayloadSchema>;
export type ForkNoticePayload = z.infer<typeof forkNoticePayloadSchema>;
export type CacheWarmPayload = z.infer<typeof cacheWarmPayloadSchema>;
export type ToolCallOutcome = z.infer<typeof toolCallOutcomeSchema>;
export type ToolCallResponsePayload = z.infer<
  typeof toolCallResponsePayloadSchema
>;
export type CompactionPayload = z.infer<typeof compactionPayloadSchema>;
export type LlmRepresentation = z.infer<typeof llmRepresentationSchema>;
export type ConversationEventType = z.infer<typeof conversationEventTypeSchema>;
export type ConversationEvent = z.infer<typeof conversationEventSchema>;
export type EventTreeNode = z.infer<typeof eventTreeNodeSchema>;

// Signatures are provider-replay state; the server replays from storage, clients never read them.
const transferredAssistantContentSchema = z.discriminatedUnion("type", [
  textContentSchema.omit({ textSignature: true }),
  thinkingContentSchema.omit({ thinkingSignature: true }),
  toolCallContentSchema,
]);
export const transferredConversationEventSchema = z.discriminatedUnion("type", [
  conversationEventSchema.options[0],
  conversationEventSchema.options[1].extend({
    payload: assistantMessagePayloadSchema.extend({
      content: z.array(transferredAssistantContentSchema),
    }),
  }),
  conversationEventSchema.options[2],
  conversationEventSchema.options[4],
  conversationEventSchema.options[3].extend({
    payload: toolCallResponsePayloadSchema.omit({ agentProjection: true }),
  }),
]);
export type TransferredConversationEvent = z.infer<
  typeof transferredConversationEventSchema
>;
function hasSignature(block: AssistantContent): boolean {
  return block.type === "text"
    ? block.textSignature !== undefined
    : block.type === "thinking" && block.thinkingSignature !== undefined;
}
/** Drops server-only fields; returns the input untouched when there is nothing to drop. */
export function transferConversationEvent(
  event: ConversationEvent | TransferredConversationEvent,
): TransferredConversationEvent {
  if (event.type === "tool_call_response") {
    if (!("agentProjection" in event.payload)) return event;
    const { agentProjection, ...payload } = event.payload;
    void agentProjection;
    return { ...event, payload };
  }
  if (event.type === "assistant_message") {
    if (!(event.payload.content as AssistantContent[]).some(hasSignature))
      return event;
    const content = (event.payload.content as AssistantContent[]).map(
      (block) => {
        if (block.type === "text") {
          const { textSignature, ...rest } = block;
          void textSignature;
          return rest;
        }
        if (block.type === "thinking") {
          const { thinkingSignature, ...rest } = block;
          void thinkingSignature;
          return rest;
        }
        return block;
      },
    );
    return { ...event, payload: { ...event.payload, content } };
  }
  return event;
}
