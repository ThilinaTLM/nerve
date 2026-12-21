import { cleanupSessionResources } from "@earendil-works/pi-ai";
import type {
  Api,
  AssistantMessage,
  AssistantMessageEventStream,
  Context,
  Model,
  SimpleStreamOptions,
} from "@earendil-works/pi-ai";
import { normalizeContext } from "@earendil-works/pi-ai/utils/transcript";
import { uuidv7 } from "../conversation/uuid.js";
import { ensureProviderForModel, getModelRegistry } from "./model-registry.js";

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function usesOpenCodeSession(model: Model<Api>): boolean {
  if (model.provider === "opencode" || model.provider === "opencode-go")
    return true;
  try {
    return new URL(model.baseUrl).hostname === "opencode.ai";
  } catch {
    return false;
  }
}

function withDetailedOpenAICodexReasoningSummary(payload: unknown): unknown {
  if (!isRecord(payload) || !isRecord(payload.reasoning)) return payload;
  return {
    ...payload,
    reasoning: { ...payload.reasoning, summary: "detailed" },
  };
}

export function withNerveSimpleStreamDefaults(
  model: Model<Api>,
  options?: SimpleStreamOptions,
): SimpleStreamOptions | undefined {
  // OpenCode endpoints require a routing session header. Requests that have
  // a conversation identity pass it through; auxiliary calls get a fresh one.
  const withSession =
    usesOpenCodeSession(model) && !options?.sessionId
      ? { ...options, sessionId: uuidv7() }
      : options;
  if (model.api !== "openai-codex-responses") return withSession;
  const onPayload = withSession?.onPayload;
  return {
    ...withSession,
    onPayload: async (payload, payloadModel) => {
      const preferredPayload = withDetailedOpenAICodexReasoningSummary(payload);
      if (!onPayload) return preferredPayload;
      const replacement = await onPayload(preferredPayload, payloadModel);
      return replacement === undefined ? preferredPayload : replacement;
    },
  };
}

export function streamSimpleWithModel(
  model: Model<Api>,
  context: Context,
  options?: SimpleStreamOptions,
): AssistantMessageEventStream {
  ensureProviderForModel(model);
  const models = getModelRegistry();
  const streamOptions = withNerveSimpleStreamDefaults(model, options);
  const provider = models.getProvider(model.provider);
  if (options?.apiKey !== undefined && provider && !provider.auth.apiKey) {
    return provider.streamSimple(
      model,
      normalizeContext(context),
      streamOptions,
    );
  }
  return models.streamSimple(model, context, streamOptions);
}

/**
 * Frees pi-ai's per-session provider state (Anthropic message threads, strict tool
 * limits) for sessions that ended. Best effort: cleanup never fails the caller.
 */
export function cleanupProviderSessionResources(sessionIds: string[]): void {
  for (const sessionId of sessionIds) {
    try {
      cleanupSessionResources(sessionId);
    } catch {
      // Leftover state is bounded by pi-ai and expires on the provider.
    }
  }
}

export async function completeSimpleWithModel(
  model: Model<Api>,
  context: Context,
  options?: SimpleStreamOptions,
): Promise<AssistantMessage> {
  return await streamSimpleWithModel(model, context, options).result();
}
