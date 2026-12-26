import {
  type Context,
  fauxAssistantMessage,
  type Message,
} from "@earendil-works/pi-ai";
import type {
  ManagedFauxProviderHandle,
  StreamRegistry,
} from "../registries.js";

export const NERVE_FAUX_PROVIDER = "nerve-faux";

function userMessageText(message: Extract<Message, { role: "user" }>): string {
  if (typeof message.content === "string") return message.content;
  return message.content
    .filter((block) => block.type === "text")
    .map((block) => block.text)
    .join("\n");
}

const respond = (context: Context) => {
  const latest = [...context.messages]
    .reverse()
    .find((message) => message.role === "user");
  const prompt = latest ? userMessageText(latest) : "";
  return fauxAssistantMessage(
    [
      "I’m the temporary Nerve agent runtime.",
      "",
      prompt
        ? `I received your prompt: “${prompt.slice(0, 240)}${prompt.length > 240 ? "…" : ""}”`
        : "I did not receive a user prompt.",
      "",
      "The orchestrator, HTTP API, WebSocket event stream, and prompt plumbing are connected. Real provider execution can use a configured model/API key; otherwise this faux model keeps local development deterministic.",
    ].join("\n"),
  );
};

/** The model that needs no credentials and echoes the last prompt. */
export function registerNerveFauxProvider(registry: StreamRegistry) {
  return registry.registerFaux({
    provider: NERVE_FAUX_PROVIDER,
    models: [{ id: "faux-fast", name: "Nerve Faux Fast" }],
    tokensPerSecond: 80,
    tokenSize: { min: 10, max: 22 },
  });
}

/** pi's faux provider answers one queued response per request. */
export function queueNerveFauxResponse(faux: ManagedFauxProviderHandle): void {
  faux.appendResponses([respond]);
}
