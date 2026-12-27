import {
  type Api,
  createProvider,
  type CredentialStore,
  envApiKeyAuth,
  type FauxProviderHandle,
  fauxProvider,
  type Model,
  type ModelsStore,
  type ProviderStreams,
  type RegisterFauxProviderOptions,
} from "@earendil-works/pi-ai";
import { anthropicMessagesApi } from "@earendil-works/pi-ai/api/anthropic-messages.lazy";
import { azureOpenAIResponsesApi } from "@earendil-works/pi-ai/api/azure-openai-responses.lazy";
import { bedrockConverseStreamApi } from "@earendil-works/pi-ai/api/bedrock-converse-stream.lazy";
import { googleGenerativeAIApi } from "@earendil-works/pi-ai/api/google-generative-ai.lazy";
import { googleVertexApi } from "@earendil-works/pi-ai/api/google-vertex.lazy";
import { mistralConversationsApi } from "@earendil-works/pi-ai/api/mistral-conversations.lazy";
import { openAICodexResponsesApi } from "@earendil-works/pi-ai/api/openai-codex-responses.lazy";
import { openAICompletionsApi } from "@earendil-works/pi-ai/api/openai-completions.lazy";
import { openAIResponsesApi } from "@earendil-works/pi-ai/api/openai-responses.lazy";
import { piMessagesApi } from "@earendil-works/pi-ai/api/pi-messages.lazy";
import { builtinModels } from "@earendil-works/pi-ai/providers/all";
import "./pi-ai-bundle-support.js";
import { testOAuthProvider } from "./providers/testOAuth.js";

export type ManagedFauxProviderHandle = FauxProviderHandle;

export class RefreshDisabledError extends Error {
  constructor(providerId: string) {
    super(
      `The ${providerId} sign-in has expired and OAuth refresh is off (NERVE_OAUTH_REFRESH=off).`,
    );
  }
}

/**
 * The auth registry: stored credentials and dynamic catalogs. It answers which
 * credentials a model needs and runs sign-in.
 */
export function createAuthRegistry(options: {
  credentials: CredentialStore;
  modelsStore: ModelsStore;
  oauthRefresh: boolean;
  testProviders: boolean;
}) {
  const registry = builtinModels({
    credentials: options.credentials,
    modelsStore: options.modelsStore,
  });
  if (options.testProviders) registry.setProvider(testOAuthProvider());
  if (!options.oauthRefresh) {
    for (const provider of registry.getProviders()) {
      const oauth = provider.auth.oauth;
      if (!oauth) continue;
      // Returning the stored credential makes pi use it and write nothing.
      oauth.refresh = async (credential) => {
        if (Date.now() < credential.expires) return credential;
        throw new RefreshDisabledError(provider.id);
      };
    }
  }
  return registry;
}

export type AuthRegistry = ReturnType<typeof createAuthRegistry>;

const apiStreams: Partial<Record<Api, ProviderStreams>> = {
  "anthropic-messages": anthropicMessagesApi(),
  "azure-openai-responses": azureOpenAIResponsesApi(),
  "bedrock-converse-stream": bedrockConverseStreamApi(),
  "google-generative-ai": googleGenerativeAIApi(),
  "google-vertex": googleVertexApi(),
  "mistral-conversations": mistralConversationsApi(),
  "openai-codex-responses": openAICodexResponsesApi(),
  "openai-completions": openAICompletionsApi(),
  "openai-responses": openAIResponsesApi(),
  "pi-messages": piMessagesApi(),
};

/**
 * The stream registry sends requests. Its credential store is empty, so without
 * an explicit key it uses only the environment and ambient files. It shares the
 * auth registry's provider objects, and so their dynamic catalogs.
 */
export class StreamRegistry {
  readonly models = builtinModels();
  #managed = new Set<string>();
  #custom = new Map<string, Map<string, Model<Api>>>();

  constructor(auth: AuthRegistry) {
    for (const provider of auth.getProviders()) {
      this.models.setProvider(provider);
      this.#managed.add(provider.id);
    }
  }

  registerFaux(
    options: RegisterFauxProviderOptions,
  ): ManagedFauxProviderHandle {
    const provider = fauxProvider(options);
    this.models.setProvider(provider.provider);
    return provider;
  }

  /** Registers the provider of a custom model on first use. */
  ensureProviderForModel(model: Model<Api>): void {
    if (this.#managed.has(model.provider) || model.provider === "nerve-faux") {
      return;
    }
    if (this.models.getModel(model.provider, model.id)) return;
    if (!apiStreams[model.api]) {
      throw new Error(
        `Unsupported pi-ai API for custom provider: ${model.api}`,
      );
    }
    let byModelId = this.#custom.get(model.provider);
    if (!byModelId) {
      byModelId = new Map();
      this.#custom.set(model.provider, byModelId);
    }
    byModelId.set(model.id, model);
    this.models.setProvider(
      createProvider({
        id: model.provider,
        name: model.provider,
        auth: { apiKey: envApiKeyAuth(`${model.provider} API key`, []) },
        models: Array.from(byModelId.values()),
        api: apiStreams,
      }),
    );
  }
}
