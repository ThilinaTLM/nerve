import type { DeviceKind } from "@nervekit/contracts/access";
import { logout, redeemPairingCode } from "../api/access.api";

/** Redeems a pairing code; the server sets the device cookie. */
export async function pairThisDevice(input: {
  code: string;
  deviceName: string;
  kind: DeviceKind;
}): Promise<void> {
  await redeemPairingCode(input);
}

/**
 * Signs this device out and reloads, so no cached workspace state outlives the
 * credential; the reloaded page shows pairing.
 */
export async function signOutThisDevice(): Promise<void> {
  await logout();
  location.reload();
}
