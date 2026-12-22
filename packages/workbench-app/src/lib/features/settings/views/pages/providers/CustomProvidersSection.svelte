<script lang="ts">
import { PageItem } from "@nervekit/ui-kit/components/composites/page";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import ProviderIcon from "$lib/presentation/model-picker/ProviderIcon.svelte";
import Trash2 from "@lucide/svelte/icons/trash-2";
import { IconAction } from "@nervekit/ui-kit/components/composites/icon-action";
import type { AuthProviderMetadata, CustomProvider } from "$lib/api";
import { deleteCustomProvider } from "$lib/api";
import ConfirmDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import { providerCatalogState } from "$lib/features/settings/state/provider-catalog-state.svelte";
import { refreshProviderCatalog } from "$lib/features/settings/state/provider-catalog-actions.svelte";
import SettingsEntityListSection from "../../shared/settings-entity-list-section.svelte";
import CustomProviderDialog from "./CustomProviderDialog.svelte";

type Props = {
  authProviders?: AuthProviderMetadata[];
};

let { authProviders = [] }: Props = $props();

let dialogOpen = $state(false);
let deleteError = $state<string | undefined>(undefined);
let editing = $state<CustomProvider | undefined>(undefined);
let pendingDelete = $state<CustomProvider | undefined>(undefined);

const providers = $derived(
  [...providerCatalogState.customProviders].sort((a, b) =>
    a.displayName.localeCompare(b.displayName),
  ),
);
/** Ids a new provider cannot take: built-in, signed-in and custom ones. */
const takenIds = $derived([
  ...authProviders.map((provider) => ({
    id: provider.provider,
    name: provider.displayName,
  })),
  ...providers.map((provider) => ({
    id: provider.id,
    name: provider.displayName,
  })),
]);
const modelCountByProvider = $derived(
  providerCatalogState.modelDefinitions.reduce<Map<string, number>>(
    (map, model) => {
      map.set(model.provider, (map.get(model.provider) ?? 0) + 1);
      return map;
    },
    new Map(),
  ),
);

function keyConfigured(id: string): boolean {
  const meta = authProviders.find((provider) => provider.provider === id);
  return Boolean(meta?.configured && meta.credentialType === "api_key");
}

function openAdd(): void {
  editing = undefined;
  dialogOpen = true;
}

function openEdit(provider: CustomProvider): void {
  editing = provider;
  dialogOpen = true;
}

async function confirmDelete(): Promise<void> {
  const provider = pendingDelete;
  if (!provider) return;
  deleteError = undefined;
  try {
    await deleteCustomProvider(provider.id);
    await refreshProviderCatalog();
  } catch (error) {
    deleteError = error instanceof Error ? error.message : String(error);
  } finally {
    pendingDelete = undefined;
  }
}
</script>

<SettingsEntityListSection
  addLabel="Add provider"
  addTourId="setup-auth-add-custom-provider"
  emptyTitle="No custom providers"
  emptyDescription="Add a custom provider to connect a local or self-hosted endpoint."
  items={providers}
  listAriaLabel="Custom providers"
  itemKey={(provider) => provider.id}
  onAdd={openAdd}
>
  {#snippet row(provider)}
    <PageItem
      title={provider.displayName}
      summary={`${provider.id} · ${provider.api} · ${provider.baseUrl} · ${modelCountByProvider.get(provider.id) ?? 0} models`}
      problem={keyConfigured(provider.id) ? undefined : "No API key"}
      problemAction={{ label: "Add key", onclick: () => openEdit(provider) }}
      onOpen={() => openEdit(provider)}
      openLabel={`Edit ${provider.displayName}`}
    >
      {#snippet leading()}
        <ProviderIcon provider={provider.id} class="size-4 shrink-0" />
      {/snippet}
      {#snippet actions()}
        <IconAction
          icon={Trash2}
          label="Delete provider"
          tone="destructive"
          onclick={() => (pendingDelete = provider)}
        />
      {/snippet}
    </PageItem>
  {/snippet}
  {#snippet below()}
    {#if deleteError}<Callout
        layout="block"
        tone="destructive"
        text={deleteError}
      />{/if}
  {/snippet}
</SettingsEntityListSection>

<CustomProviderDialog
  bind:open={dialogOpen}
  provider={editing}
  taken={takenIds}
  hasKey={editing ? keyConfigured(editing.id) : false}
/>

<ConfirmDialog
  open={!!pendingDelete}
  title="Delete custom provider?"
  description={pendingDelete
    ? `This removes “${pendingDelete.displayName}”, its stored API key, and its ${modelCountByProvider.get(pendingDelete.id) ?? 0} model(s).`
    : ""}
  confirmLabel="Delete"
  destructive
  onConfirm={() => void confirmDelete()}
  onOpenChange={(open) => {
    if (!open) pendingDelete = undefined;
  }}
/>
