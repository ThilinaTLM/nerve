<!--
  The More section of a page with sub-pages: one row per sub-page; a row
  opens it as the page's detail (`Page › Sub-page`).
-->
<script lang="ts">
import {
  PageItem,
  PageList,
} from "@nervekit/ui-kit/components/composites/page";
import { SettingsSection } from "$lib/presentation/settings";
import { SUBPAGES_SECTION } from "$lib/features/settings/registry/settings-page-data";
import { settingsSubpageIcons } from "$lib/features/settings/registry/settings-pages";

let {
  subpages,
  onOpen,
}: {
  subpages: { id: string; label: string; description: string }[];
  onOpen: (id: string) => void;
} = $props();
</script>

<SettingsSection
  id={SUBPAGES_SECTION.id}
  title={SUBPAGES_SECTION.label}
  surface={false}
>
  <PageList ariaLabel={SUBPAGES_SECTION.label}>
    {#each subpages as subpage (subpage.id)}
      <PageItem
        title={subpage.label}
        summary={subpage.description}
        icon={settingsSubpageIcons[subpage.id]}
        onOpen={() => onOpen(subpage.id)}
      />
    {/each}
  </PageList>
</SettingsSection>
