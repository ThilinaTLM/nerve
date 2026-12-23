<script lang="ts">
import {
  PageEmptyState,
  PageItem,
  PageList,
} from "@nervekit/ui-kit/components/composites/page";
import NotebookPen from "@lucide/svelte/icons/notebook-pen";
import QrCodeIcon from "@lucide/svelte/icons/qr-code";
import ShieldAlert from "@lucide/svelte/icons/shield-alert";
import Trash2 from "@lucide/svelte/icons/trash-2";
import type { DeviceView } from "@nervekit/contracts/access";
import { Badge } from "@nervekit/ui-kit/components/ui/badge";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import ConfirmDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import IconAction from "@nervekit/ui-kit/components/composites/icon-action";
import { Skeleton } from "@nervekit/ui-kit/components/ui/skeleton";
import { onMount } from "svelte";
import { workspaceSelectors } from "$lib/application/workspace";
import { SettingsSection } from "$lib/presentation/settings";
import { DevicesPageController } from "../state/devices-page.svelte";
import { formatLastSeen, kindLabel, methodLabel } from "../state/device-format";
import PairDeviceDialog from "./PairDeviceDialog.svelte";
import RenameDeviceDialog from "./RenameDeviceDialog.svelte";

const tunnel = $derived(workspaceSelectors.status?.tunnel);
const controller = new DevicesPageController();

let pairOpen = $state(false);
let renaming = $state<DeviceView | undefined>();
let renameOpen = $state(false);
let revoking = $state<DeviceView | undefined>();
let revokeOpen = $state(false);
let revokeOthersOpen = $state(false);

onMount(() => {
  controller.start();
  return () => controller.dispose();
});

const otherDevices = $derived(
  controller.devices.filter((device) => !device.current),
);
const now = Date.now();
</script>

{#if controller.errorMessage}
  <Callout layout="block" tone="destructive" text={controller.errorMessage} />
{/if}

{#if controller.legacyBearerSeen}
  <Callout
    layout="block"
    tone="warning"
    icon={ShieldAlert}
    title="A remote client used the daemon token"
    text="Using the daemon token from another machine is deprecated and will stop working. Pair that client as a device instead, then rotate the local token."
  />
{/if}

<SettingsSection
  id="devices"
  title="Devices"
  description={`Browsers and apps that can open this Nerve. Each has its own revocable credential.${
    tunnel?.state === "ready"
      ? ` Phones on your tailnet can pair at ${tunnel.url}.`
      : ""
  }`}
  surface={false}
>
  {#snippet actions()}
    <Button
      variant="outline"
      size="sm"
      disabled={otherDevices.length === 0}
      onclick={() => (revokeOthersOpen = true)}
    >
      Revoke all others
    </Button>
    <Button size="sm" onclick={() => (pairOpen = true)}>
      <QrCodeIcon /> Pair a device
    </Button>
  {/snippet}
  {#if controller.loading}
    <Skeleton class="h-9 w-full" />
  {:else if controller.devices.length === 0}
    <PageEmptyState
      variant="card"
      icon={QrCodeIcon}
      title="No paired devices"
      description="Pair a phone or another browser to open Nerve from it."
    />
  {:else}
    <PageList ariaLabel="Devices">
      {#each controller.devices as device (device.id)}
        <PageItem
          title={device.name}
          summary={`${kindLabel(device.kind)} · ${methodLabel(device.method)} · ${
            device.current
              ? "active now"
              : `seen ${formatLastSeen(device.lastSeenAt, now)}`
          }`}
        >
          {#snippet badges()}
            {#if device.current}<Badge variant="brand">This device</Badge>{/if}
            {#if device.status === "expired"}
              <Badge variant="warning">Expired</Badge>
            {/if}
          {/snippet}
          {#snippet actions()}
            <IconAction
              icon={NotebookPen}
              label="Rename device"
              onclick={() => {
                renaming = device;
                renameOpen = true;
              }}
            />
            {#if !device.current}
              <IconAction
                icon={Trash2}
                tone="destructive"
                label={device.status === "expired"
                  ? "Dismiss"
                  : "Revoke device"}
                onclick={() => {
                  if (device.status === "expired")
                    void controller.revoke(device.id);
                  else {
                    revoking = device;
                    revokeOpen = true;
                  }
                }}
              />
            {/if}
          {/snippet}
        </PageItem>
      {/each}
    </PageList>
  {/if}
</SettingsSection>

<PairDeviceDialog
  bind:open={pairOpen}
  secureTransport={controller.session?.secureTransport ?? false}
  createCode={() => controller.createPairing()}
/>

<RenameDeviceDialog
  bind:open={renameOpen}
  title="Rename device"
  label="Device name"
  initialName={renaming?.name ?? ""}
  onSubmit={(name) =>
    renaming ? controller.rename(renaming.id, name) : Promise.resolve(false)}
/>

<ConfirmDialog
  bind:open={revokeOpen}
  destructive
  title={`Revoke ${revoking?.name ?? "device"}?`}
  description="It is signed out immediately and has to be paired again."
  confirmLabel="Revoke"
  onConfirm={() => revoking && void controller.revoke(revoking.id)}
/>

<ConfirmDialog
  bind:open={revokeOthersOpen}
  destructive
  title="Revoke all other devices?"
  description="Every device except this one is signed out immediately."
  confirmLabel="Revoke all others"
  onConfirm={() => void controller.revokeOthers()}
/>
