import type {
  Api,
  AssistantMessage,
  AssistantMessageEvent,
  Context,
  Model,
  SimpleStreamOptions,
} from "@earendil-works/pi-ai";
import { getCacheWarmingRequestOptions } from "@earendil-works/pi-ai";
import { normalizeContext } from "@earendil-works/pi-ai/utils/transcript";
import { isContextOverflowAssistantMessage } from "./overflow.js";
import { isRetryableProviderError } from "./provider-errors.js";
import type { StreamRegistry } from "./registries.js";
import { uuidv7 } from "./uuid.js";

export type StreamParams = {
  model: Model<Api>;
  context: Context;
  options: SimpleStreamOptions;
  mode?: "warm";
};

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
  options: SimpleStreamOptions,
): SimpleStreamOptions {
  // OpenCode endpoints require a routing session header. Requests that have
  // a conversation identity pass it through; auxiliary calls get a fresh one.
  const withSession =
    usesOpenCodeSession(model) && !options.sessionId
      ? { ...options, sessionId: uuidv7() }
      : options;
  if (model.api !== "openai-codex-responses") return withSession;
  return {
    ...withSession,
    onPayload: (payload) => withDetailedOpenAICodexReasoningSummary(payload),
  };
}

function startStream(
  registry: StreamRegistry,
  { model, context, options, mode }: StreamParams,
  signal: AbortSignal,
) {
  registry.ensureProviderForModel(model);
  const request =
    mode === "warm"
      ? getCacheWarmingRequestOptions(options, signal)
      : { ...options, signal };
  const streamOptions = withNerveSimpleStreamDefaults(model, request);
  const provider = registry.models.getProvider(model.provider);
  // pi ignores a key for a provider without API-key auth (`openai-codex`).
  if (request.apiKey !== undefined && provider && !provider.auth.apiKey) {
    return provider.streamSimple(
      model,
      normalizeContext(context),
      streamOptions,
    );
  }
  return registry.models.streamSimple(model, context, streamOptions);
}

const HIGH_SURROGATE_AT_END = /[\uD800-\uDBFF]$/;

/**
 * Turns pi's events into wire events. Partial messages never cross the wire,
 * and a surrogate pair is never split across two deltas.
 */
export class StreamEventEncoder {
  #held = new Map<number, string>();
  #calls = new Map<number, { id: string; name: string }>();

  constructor(private readonly emit: (event: object) => void) {}

  push(event: AssistantMessageEvent): void {
    switch (event.type) {
      case "start":
        this.emit({ type: "start" });
        break;
      case "text_delta":
      case "thinking_delta": {
        const delta = this.#join(event.contentIndex, event.delta);
        // Empty because held back; pi's own empty deltas are passed on.
        if (delta || !event.delta)
          this.emit({
            type: event.type,
            contentIndex: event.contentIndex,
            delta,
          });
        break;
      }
      case "toolcall_start": {
        const call = event.partial.content[event.contentIndex];
        if (call?.type !== "toolCall") break;
        this.#calls.set(event.contentIndex, { id: call.id, name: call.name });
        this.emit({
          type: event.type,
          contentIndex: event.contentIndex,
          id: call.id,
          name: call.name,
        });
        break;
      }
      case "toolcall_delta": {
        const call = event.partial.content[event.contentIndex];
        if (call?.type !== "toolCall") break;
        const sent = this.#calls.get(event.contentIndex);
        const changed = {
          ...(sent?.id !== call.id ? { id: call.id } : {}),
          ...(sent?.name !== call.name ? { name: call.name } : {}),
        };
        const delta = this.#join(event.contentIndex, event.delta);
        if (!delta && event.delta && Object.keys(changed).length === 0) break;
        this.#calls.set(event.contentIndex, { id: call.id, name: call.name });
        this.emit({
          type: event.type,
          contentIndex: event.contentIndex,
          delta,
          ...changed,
        });
        break;
      }
      case "text_end":
        this.#flush(event.contentIndex, "text_delta");
        break;
      case "thinking_end":
        this.#flush(event.contentIndex, "thinking_delta");
        break;
      case "toolcall_end":
        this.#flush(event.contentIndex, "toolcall_delta");
        break;
    }
  }

  #join(contentIndex: number, delta: string): string {
    let text = (this.#held.get(contentIndex) ?? "") + delta;
    this.#held.delete(contentIndex);
    if (HIGH_SURROGATE_AT_END.test(text)) {
      this.#held.set(contentIndex, text.slice(-1));
      text = text.slice(0, -1);
    }
    return text;
  }

  #flush(contentIndex: number, type: string): void {
    const delta = this.#held.get(contentIndex);
    if (delta === undefined) return;
    this.#held.delete(contentIndex);
    this.emit({ type, contentIndex, delta });
  }
}

export async function runStream(
  registry: StreamRegistry,
  params: StreamParams,
  signal: AbortSignal,
  emit: (event: object) => void,
) {
  const stream = startStream(registry, params, signal);
  const encoder = new StreamEventEncoder(emit);
  for await (const event of stream) encoder.push(event);
  const message: AssistantMessage = await stream.result();
  return {
    message,
    classification: {
      retryable:
        message.stopReason === "error" &&
        isRetryableProviderError(message.errorMessage),
      contextOverflow: isContextOverflowAssistantMessage(message),
    },
  };
}
