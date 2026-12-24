import type { AgentCustomModel } from "@nervekit/harness/models";
import {
  type CustomProvider,
  type ModelDefinition,
  type ProviderCatalog,
  providerCatalogSchema,
} from "@nervekit/contracts/providers";
import { type HeaderConfig } from "@nervekit/contracts/settings";
import type { InitializedStorage } from "../../infrastructure/storage-bootstrap/index.js";
import { serializeSettingsMutation } from "../../infrastructure/storage-bootstrap/settings-mutations.js";
import { writeHomeConfiguration } from "../../infrastructure/configuration/index.js";

/** Non-sensitive provider/model metadata stored in config/providers.json. */
export class ProviderCatalogStore {
  #catalog: ProviderCatalog = { version: 1, providers: [], models: [] };
  #loaded = false;

  constructor(private readonly storage: InitializedStorage) {}

  async load(): Promise<ProviderCatalog> {
    this.#catalog = toCatalog(this.storage.configuration.providers);
    this.#loaded = true;
    return this.#catalog;
  }

  async ensureLoaded(): Promise<void> {
    if (!this.#loaded) await this.load();
  }

  get catalog(): ProviderCatalog {
    return toCatalog(this.storage.configuration.providers);
  }

  private write(
    update: (current: ProviderCatalog) => ProviderCatalog,
  ): Promise<ProviderCatalog> {
    return serializeSettingsMutation(this.storage, async () => {
      const validated = providerCatalogSchema.parse(
        update(toCatalog(this.storage.configuration.providers)),
      );
      const stored = this.storage.configuration.providers;
      this.storage.configuration = await writeHomeConfiguration(
        this.storage.paths,
        {
          ...this.storage.configuration,
          providers: {
            version: 1,
            providers: validated.providers.map(({ headers, ...provider }) => ({
              ...provider,
              headers: storedHeaders(
                headers,
                stored.providers.find((item) => item.id === provider.id)
                  ?.headers,
              ),
            })),
            models: validated.models.map(({ headers, ...model }) => {
              const merged = storedHeaders(
                headers ?? {},
                stored.models.find(
                  (item) =>
                    item.provider === model.provider &&
                    item.modelId === model.modelId,
                )?.headers,
              );
              return {
                ...model,
                ...(headers || Object.keys(merged).length > 0
                  ? { headers: merged }
                  : {}),
              };
            }),
            authentication: stored.authentication,
          },
        },
        ["providers"],
      );
      this.#catalog = validated;
      return validated;
    });
  }

  async upsertProvider(provider: CustomProvider): Promise<ProviderCatalog> {
    await this.ensureLoaded();
    return this.write((current) => ({
      ...current,
      providers: [
        ...current.providers.filter((item) => item.id !== provider.id),
        provider,
      ],
    }));
  }

  async deleteProvider(id: string): Promise<ProviderCatalog> {
    await this.ensureLoaded();
    return this.write((current) => ({
      ...current,
      providers: current.providers.filter((provider) => provider.id !== id),
      models: current.models.filter((model) => model.provider !== id),
    }));
  }

  async upsertModel(model: ModelDefinition): Promise<ProviderCatalog> {
    await this.ensureLoaded();
    return this.write((current) => ({
      ...current,
      models: [
        ...current.models.filter(
          (item) =>
            item.provider !== model.provider || item.modelId !== model.modelId,
        ),
        model,
      ],
    }));
  }

  async deleteModel(
    provider: string,
    modelId: string,
  ): Promise<ProviderCatalog> {
    await this.ensureLoaded();
    return this.write((current) => ({
      ...current,
      models: current.models.filter(
        (model) => model.provider !== provider || model.modelId !== modelId,
      ),
    }));
  }

  async resolvedModelsWithCredentials(
    getCredential: (name: string) => Promise<string | undefined>,
  ): Promise<AgentCustomModel[]> {
    const configuration = this.storage.configuration;
    const providers = new Map(
      configuration.providers.providers.map((provider) => [
        provider.id,
        provider,
      ]),
    );
    return Promise.all(
      configuration.providers.models.map(async (model) => {
        const provider = providers.get(model.provider);
        return {
          ...model,
          ...((model.api ?? provider?.api)
            ? { api: model.api ?? provider?.api }
            : {}),
          ...((model.baseUrl ?? provider?.baseUrl)
            ? { baseUrl: model.baseUrl ?? provider?.baseUrl }
            : {}),
          headers: {
            ...(provider
              ? await resolveHeaders(provider.headers, getCredential)
              : {}),
            ...(model.headers
              ? await resolveHeaders(model.headers, getCredential)
              : {}),
          },
          compat: model.compat ?? provider?.compat,
        };
      }),
    );
  }

  providerDisplayNames(): Map<string, string> {
    return new Map(
      this.catalog.providers.map((provider) => [
        provider.id,
        provider.displayName,
      ]),
    );
  }

  resolvedModels(): AgentCustomModel[] {
    const catalog = this.catalog;
    const providerById = new Map(
      catalog.providers.map((provider) => [provider.id, provider]),
    );
    return catalog.models.map((model) => {
      const provider = providerById.get(model.provider);
      return {
        provider: model.provider,
        modelId: model.modelId,
        name: model.name,
        ...((model.api ?? provider?.api)
          ? { api: model.api ?? provider?.api }
          : {}),
        ...((model.baseUrl ?? provider?.baseUrl)
          ? { baseUrl: model.baseUrl ?? provider?.baseUrl }
          : {}),
        reasoning: model.reasoning,
        supportedThinkingLevels: model.supportedThinkingLevels,
        thinkingLevelMap: model.thinkingLevelMap,
        input: model.input,
        cost: model.cost,
        contextWindow: model.contextWindow,
        maxTokens: model.maxTokens,
        samplingParams: model.samplingParams,
        headers: { ...(provider?.headers ?? {}), ...(model.headers ?? {}) },
        compat: model.compat ?? provider?.compat,
      };
    });
  }
}

function toCatalog(
  config: InitializedStorage["configuration"]["providers"],
): ProviderCatalog {
  return providerCatalogSchema.parse({
    version: 1,
    providers: config.providers.map((provider) => ({
      ...provider,
      headers: resolveLiteralHeaders(provider.headers),
    })),
    models: config.models.map((model) => ({
      ...model,
      ...(model.headers
        ? { headers: resolveLiteralHeaders(model.headers) }
        : {}),
    })),
  });
}

function resolveLiteralHeaders(
  headers: Record<string, HeaderConfig>,
): Record<string, string> {
  return Object.fromEntries(
    Object.entries(headers).flatMap(([name, value]) =>
      "value" in value ? [[name, value.value]] : [],
    ),
  );
}

async function resolveHeaders(
  headers: Record<string, HeaderConfig>,
  getCredential: (name: string) => Promise<string | undefined>,
): Promise<Record<string, string>> {
  const output: Record<string, string> = {};
  for (const [name, source] of Object.entries(headers)) {
    const value =
      "value" in source ? source.value : await getCredential(source.credential);
    if (value !== undefined) output[name] = value;
  }
  return output;
}

/**
 * The headers to write for an entry: the literal ones from the catalog, plus the
 * `{ credential }` references already stored. Catalog reads hide the references,
 * so a save cannot carry them back. A literal header of the same name replaces one.
 */
function storedHeaders(
  literal: Record<string, string>,
  previous: Record<string, HeaderConfig> = {},
): Record<string, HeaderConfig> {
  const literalNames = new Set(
    Object.keys(literal).map((name) => name.toLowerCase()),
  );
  return Object.fromEntries([
    ...Object.entries(previous).filter(
      ([name, source]) =>
        "credential" in source && !literalNames.has(name.toLowerCase()),
    ),
    ...Object.entries(literal).map(
      ([name, value]) => [name, { value }] as const,
    ),
  ]);
}
