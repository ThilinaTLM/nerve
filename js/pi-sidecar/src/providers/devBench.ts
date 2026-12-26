import {
  type Context,
  fauxAssistantMessage,
  fauxText,
  fauxThinking,
  fauxToolCall,
} from "@earendil-works/pi-ai";
import type {
  ManagedFauxProviderHandle,
  StreamRegistry,
} from "../registries.js";
import {
  buildDevScript,
  DEV_BENCH_FIRST_TOKEN_MS,
  DEV_BENCH_MODEL,
  DEV_BENCH_MODEL_NAME,
  DEV_BENCH_PROVIDER,
  DEV_BENCH_TOKEN_SIZE,
  DEV_BENCH_TOKENS_PER_SECOND,
  type DevBenchTurn,
} from "./dev-bench-script.js";
import { resolveDevBenchTurn } from "./devBenchTurn.js";

function devBenchResponse(turn: DevBenchTurn, id: string) {
  return fauxAssistantMessage([
    fauxThinking(turn.thinking),
    fauxText(turn.text),
    ...turn.tools.map((tool, index) =>
      fauxToolCall(tool.name, tool.args as never, {
        id: turn.tools.length === 1 ? id : `${id}-${index}`,
      }),
    ),
  ]);
}

/** The dev-only scripted bench model. The server decides whether it exists. */
export function registerDevScriptedBenchProvider(
  registry: StreamRegistry,
): ManagedFauxProviderHandle {
  const handle = registry.registerFaux({
    provider: DEV_BENCH_PROVIDER,
    models: [
      {
        id: DEV_BENCH_MODEL,
        name: DEV_BENCH_MODEL_NAME,
        reasoning: true,
        contextWindow: 200_000,
        maxTokens: 16_384,
      },
    ],
    tokensPerSecond: DEV_BENCH_TOKENS_PER_SECOND,
    tokenSize: { min: DEV_BENCH_TOKEN_SIZE, max: DEV_BENCH_TOKEN_SIZE },
  });
  // Stateless: every call re-queues itself and picks its turn from the transcript.
  const respond = async (
    context: Context,
    options?: { signal?: AbortSignal },
  ) => {
    handle.appendResponses([respond]);
    await new Promise<void>((resolve) => {
      if (options?.signal?.aborted) return resolve();
      const timer = setTimeout(resolve, DEV_BENCH_FIRST_TOKEN_MS);
      options?.signal?.addEventListener(
        "abort",
        () => {
          clearTimeout(timer);
          resolve();
        },
        { once: true },
      );
    });
    const { index, dir } = resolveDevBenchTurn(context.messages);
    const script = buildDevScript(dir);
    const turn = script[Math.min(index, script.length - 1)];
    return devBenchResponse(turn, `scripted-${dir.slice(-12)}-${index}`);
  };
  handle.setResponses([respond]);
  return handle;
}
