import {
  type Api,
  type AuthEvent,
  type AuthPrompt,
  CACHE_WARMING_MAX_AGE_MS,
  CACHE_WARMING_MAX_IDLE_AGE_MS,
  type CacheWarmingPhase,
  cleanupSessionResources,
  evaluateCacheWarming,
  getCacheWarmingDelayMs,
  getPromptCacheTtlMs,
  getSupportedThinkingLevels,
  isCacheWarmingReplayable,
  type Model,
  type SimpleStreamOptions,
} from "@earendil-works/pi-ai";
import { BridgeCredentialStore, BridgeModelsStore } from "./bridge.js";
import { isRetryableProviderError } from "./provider-errors.js";
import { DEV_BENCH_PROVIDER } from "./providers/dev-bench-script.js";
import { registerDevScriptedBenchProvider } from "./providers/devBench.js";
import {
  queueNerveFauxResponse,
  registerNerveFauxProvider,
} from "./providers/faux.js";
import {
  registerScriptedProvider,
  type ScriptedStep,
} from "./providers/scripted.js";
import {
  type AuthRegistry,
  createAuthRegistry,
  type ManagedFauxProviderHandle,
  RefreshDisabledError,
  StreamRegistry,
} from "./registries.js";
import {
  type Handler,
  type Peer,
  type RequestContext,
  RpcError,
} from "./rpc.js";
import { runStream, type StreamParams } from "./stream.js";
import { transcribeWithChatGpt, type TranscribeParams } from "./transcribe.js";

export const PROTOCOL_VERSION = 1;

type Runtime = {
  auth: AuthRegistry;
  stream: StreamRegistry;
  faux: ManagedFauxProviderHandle;
  devBench?: ManagedFauxProviderHandle;
  testProviders: boolean;
  catalogRevision: number;
};

/** The handlers of the requests the server sends. */
export function createHandlers(context: {
  peer: () => Peer;
  version: string;
  piVersion: string;
  exit(): void;
}): {
  handlers: Record<string, Handler>;
  shutdown(id?: number): Promise<void>;
} {
  const credentials = new BridgeCredentialStore(context.peer);
  const modelsStore = new BridgeModelsStore(context.peer);
  let runtime: Runtime | undefined;
  const ready = (): Runtime => {
    if (!runtime) throw new RpcError("bad_request", "`hello` was not sent.");
    return runtime;
  };

  const shutdown = async (id?: number) => {
    context.peer().abortRequests(id);
    // A refresh ignores cancel: a rotated token must still be saved.
    await credentials.idle();
    try {
      cleanupSessionResources();
    } catch {
      // Best effort: the process ends anyway.
    }
  };

  const handlers: Record<string, Handler> = {
    hello: async (params: {
      protocol: number;
      devBench: boolean;
      testProviders: boolean;
      oauthRefresh: boolean;
    }) => {
      if (runtime) throw new RpcError("bad_request", "`hello` was sent twice.");
      if (params.protocol !== PROTOCOL_VERSION)
        throw new RpcError(
          "unsupported",
          `Unsupported protocol version: ${params.protocol}`,
        );
      const auth = createAuthRegistry({
        credentials,
        modelsStore,
        oauthRefresh: params.oauthRefresh,
        testProviders: params.testProviders,
      });
      const stream = new StreamRegistry(auth);
      const faux = registerNerveFauxProvider(stream);
      const devBench = params.devBench
        ? registerDevScriptedBenchProvider(stream)
        : undefined;
      // Restores cached dynamic catalogs without network.
      await auth.refresh({ allowNetwork: false });
      runtime = {
        auth,
        stream,
        faux,
        devBench,
        testProviders: params.testProviders,
        catalogRevision: 1,
      };
      return {
        protocol: PROTOCOL_VERSION,
        version: context.version,
        piVersion: context.piVersion,
        warming: {
          maxAgeMs: CACHE_WARMING_MAX_AGE_MS,
          maxIdleAgeMs: CACHE_WARMING_MAX_IDLE_AGE_MS,
        },
      };
    },

    "catalog.get": () => {
      const { auth, faux, devBench, catalogRevision } = ready();
      const spec = (model: Model<Api>) => ({
        ...model,
        supportedThinkingLevels: getSupportedThinkingLevels(model),
      });
      const providers = auth.getProviders();
      return {
        revision: catalogRevision,
        providers: providers.map((provider) => ({
          id: provider.id,
          name: provider.name,
          supportsApiKey: Boolean(provider.auth.apiKey),
          ...(provider.auth.oauth
            ? {
                oauth: {
                  name: provider.auth.oauth.name,
                  loginLabel: provider.auth.oauth.loginLabel,
                },
              }
            : {}),
        })),
        models: [
          ...faux.models.map(spec),
          // Marked faux so the picker needs no credentials.
          ...(devBench?.models ?? []).map((model) => ({
            ...spec(model),
            faux: true,
          })),
          ...providers.flatMap((provider) =>
            auth.getModels(provider.id).map(spec),
          ),
        ],
      };
    },

    "auth.check": async () => {
      const { auth } = ready();
      const checks = await Promise.all(
        auth.getProviders().map(async (provider) => {
          const check = await auth
            .checkAuth(provider.id)
            .catch(() => undefined);
          return check && { provider: provider.id, type: check.type };
        }),
      );
      return checks.filter(Boolean);
    },

    "auth.resolve": async (params: { model: Model<Api> }, request) => {
      const { auth } = ready();
      const resolution = await refreshAware(
        auth.getAuth(params.model, { signal: request.signal }),
      );
      if (!resolution) return null;
      const headers = resolution.auth.headers
        ? Object.fromEntries(
            Object.entries(resolution.auth.headers).filter(
              (entry) => entry[1] !== null,
            ),
          )
        : undefined;
      const result = {
        apiKey: resolution.auth.apiKey,
        baseUrl: resolution.auth.baseUrl,
        headers,
        env: resolution.env,
      };
      return Object.values(result).some((value) => value !== undefined)
        ? result
        : null;
    },

    "auth.apiKey": async (params: { provider: string }, request) => {
      const { auth } = ready();
      const resolution = await refreshAware(
        auth.getAuth(params.provider, { signal: request.signal }),
      );
      return { apiKey: resolution?.auth.apiKey };
    },

    "auth.login": async (
      params: { provider: string; deviceId: string },
      request,
    ) => {
      const current = ready();
      await current.auth.login(
        params.provider,
        "oauth",
        {
          signal: request.signal,
          notify: (event: AuthEvent) => request.emit({ notify: event }),
          prompt: (prompt) => ask(context.peer(), request, prompt),
        },
        { getDeviceId: () => params.deviceId },
      );
      // A new account can have other models.
      await current.auth.refresh({ force: true, signal: request.signal });
      current.catalogRevision++;
      return {};
    },

    stream: (params: StreamParams, request) => {
      const { stream, faux } = ready();
      if (params.model.provider === faux.provider.id)
        queueNerveFauxResponse(faux);
      return runStream(stream, params, request.signal, request.emit);
    },

    "errors.classify": (params: { message: string }) => ({
      retryable: isRetryableProviderError(params.message),
    }),

    "warming.plan": (params: {
      model: Model<Api>;
      options: SimpleStreamOptions;
    }) => {
      const replayable = isCacheWarmingReplayable(params.model, params.options);
      const ttlMs = getPromptCacheTtlMs(params.model, params.options);
      return {
        replayable,
        ttlMs,
        delayMs:
          ttlMs === undefined ? undefined : getCacheWarmingDelayMs(ttlMs),
      };
    },

    "warming.evaluate": (params: {
      model: Model<Api>;
      promptTokens: number;
      phase: CacheWarmingPhase;
    }) => evaluateCacheWarming(params.model, params.promptTokens, params.phase),

    "session.cleanup": (params: { sessionIds: string[] }) => {
      // Frees per-session provider state. Cleanup never fails the caller.
      for (const sessionId of params.sessionIds) {
        try {
          cleanupSessionResources(sessionId);
        } catch {
          // Leftover state is bounded by pi-ai and expires on the provider.
        }
      }
      return {};
    },

    ping: () => ({}),

    shutdown: async (_params: unknown, request) => {
      await shutdown(request.id);
      // The response is written before the process ends.
      setImmediate(() => void context.peer().flushed().then(context.exit));
      return {};
    },

    "chatgpt.transcribe": (params: TranscribeParams, request) =>
      transcribeWithChatGpt(params, request.signal),

    "test.scripted.register": (params: {
      provider?: string;
      model?: string;
      steps: ScriptedStep[];
    }) => {
      const { stream, testProviders } = ready();
      if (!testProviders || params.provider === DEV_BENCH_PROVIDER)
        throw new RpcError("unsupported", "Test providers are off.");
      return { model: registerScriptedProvider(stream, params).getModel() };
    },
  };
  return { handlers, shutdown };
}

/** pi wraps a refused refresh in "OAuth refresh failed for …"; say why instead. */
async function refreshAware<T>(operation: Promise<T>): Promise<T> {
  try {
    return await operation;
  } catch (error) {
    for (
      let cause = error as Error | undefined;
      cause;
      cause = cause.cause as Error | undefined
    ) {
      if (cause instanceof RefreshDisabledError)
        throw new RpcError("oauth", cause.message);
    }
    throw error;
  }
}

/** Forwards a sign-in prompt; pi aborts it when the browser callback wins. */
function ask(
  peer: Peer,
  request: RequestContext,
  { signal, ...prompt }: AuthPrompt,
): Promise<string> {
  const cancelled = signal
    ? AbortSignal.any([signal, request.signal])
    : request.signal;
  return new Promise((resolve, reject) => {
    const abort = () => reject(new Error("Login prompt cancelled"));
    if (cancelled.aborted) return abort();
    cancelled.addEventListener("abort", abort, { once: true });
    peer
      .request("prompt", { login: request.id, prompt }, cancelled)
      .then((result) => resolve((result as { value: string }).value), reject)
      .finally(() => cancelled.removeEventListener("abort", abort));
  });
}
