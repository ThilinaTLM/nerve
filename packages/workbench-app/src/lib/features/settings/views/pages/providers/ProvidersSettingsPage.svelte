<!--
  LLM accounts and subscriptions; custom providers and custom models open as
  sub-pages (`subpage`). User-only.
-->
<script lang="ts">
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import type { AuthProviderMetadata, ModelInfo } from "$lib/api";
import { loadProviderCatalog } from "$lib/features/settings/state/provider-catalog-actions.svelte";
import { providerCatalogState } from "$lib/features/settings/state/provider-catalog-state.svelte";
import ApiKeysSection from "./ApiKeysSection.svelte";
import CustomModelsSection from "./CustomModelsSection.svelte";
import CustomProvidersSection from "./CustomProvidersSection.svelte";
import SubscriptionsSection from "./SubscriptionsSection.svelte";

type Props = {
  authProviders: AuthProviderMetadata[];
  models: ModelInfo[];
  /** The open sub-page; omit for the page itself. */
  subpage?: "custom-providers" | "custom-models";
};
let { authProviders, models, subpage }: Props = $props();
let catalogError = $state<string | undefined>(undefined);
if (!providerCatalogState.catalogLoaded) {
  void loadProviderCatalog().catch((error) => {
    catalogError = error instanceof Error ? error.message : String(error);
  });
}
</script>

{#if subpage && catalogError}
  <Callout layout="block" tone="destructive" text={catalogError} />
{/if}
{#if subpage === "custom-providers"}
  <CustomProvidersSection {authProviders} />
{:else if subpage === "custom-models"}
  <CustomModelsSection {models} {authProviders} />
{:else}
  <SubscriptionsSection {authProviders} />
  <ApiKeysSection {authProviders} />
{/if}
