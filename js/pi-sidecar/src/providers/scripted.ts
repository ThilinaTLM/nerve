import { fauxAssistantMessage, fauxToolCall } from "@earendil-works/pi-ai";
import type { StreamRegistry } from "../registries.js";

export type ScriptedStep =
  | { type: "assistantText"; text?: string; chunks?: string[] }
  | { type: "toolCall"; name: string; args: unknown; id?: string }
  | {
      type: "toolCalls";
      calls: { name: string; args: unknown; id?: string }[];
    }
  | { type: "waitForAbort" }
  | { type: "error"; message: string; retryable?: boolean };

/** A provider that replays fixed steps, for end-to-end tests. */
export function registerScriptedProvider(
  registry: StreamRegistry,
  options: { provider?: string; model?: string; steps: ScriptedStep[] },
) {
  const provider = options.provider ?? "nerve-scripted";
  const model = options.model ?? "scripted-fast";
  const registration = registry.registerFaux({
    provider,
    models: [{ id: model, name: "Nerve Scripted Test Model" }],
    tokensPerSecond: 10_000,
    tokenSize: { min: 64, max: 256 },
  });
  registration.setResponses(
    options.steps.map((step) => async (_context, streamOptions) => {
      if (step.type === "assistantText") {
        return fauxAssistantMessage(step.text ?? step.chunks?.join("") ?? "");
      }
      if (step.type === "toolCall") {
        return fauxAssistantMessage([
          fauxToolCall(step.name, step.args as never, { id: step.id }),
        ]);
      }
      if (step.type === "toolCalls") {
        return fauxAssistantMessage(
          step.calls.map((call) =>
            fauxToolCall(call.name, call.args as never, { id: call.id }),
          ),
        );
      }
      if (step.type === "waitForAbort") {
        await new Promise<void>((resolve) => {
          if (streamOptions?.signal?.aborted) return resolve();
          streamOptions?.signal?.addEventListener("abort", () => resolve(), {
            once: true,
          });
        });
        return fauxAssistantMessage("aborted");
      }
      return fauxAssistantMessage("", {
        stopReason: "error",
        errorMessage: `${step.retryable === false ? "NON_RETRYABLE" : "RETRYABLE"}: ${step.message}`,
      });
    }),
  );
  return registration;
}
