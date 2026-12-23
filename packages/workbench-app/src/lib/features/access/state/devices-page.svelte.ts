import type {
  AccessSession,
  DeviceView,
  PairingCode,
} from "@nervekit/contracts/access";
import { onEvent } from "$lib/application/events/workbench-event-bus";
import { ControllerLifecycle } from "$lib/platform/lifecycle/controller-lifecycle";
import {
  createPairingCode,
  getAccessSession,
  listDevices,
  renameDevice,
  revokeAllDevices,
  revokeDevice,
} from "../api/access.api";
import { describeAccessError } from "./access-errors";

/** State behind the Devices section of Settings → Remote access. */
export class DevicesPageController {
  devices = $state<DeviceView[]>([]);
  session = $state<AccessSession | undefined>();
  legacyBearerSeen = $state(false);
  loading = $state(true);
  errorMessage = $state<string | undefined>();
  pairing = $state<PairingCode | undefined>();
  #life = new ControllerLifecycle();

  start(): void {
    this.#life.restart((scope) => {
      void this.load();
      const refresh = () => void this.load();
      scope.onDispose(onEvent("access.device_paired", refresh));
      scope.onDispose(onEvent("access.device_revoked", refresh));
    });
  }

  dispose(): void {
    this.#life.dispose();
  }

  async load(): Promise<void> {
    const isCurrent = this.#life.capture();
    try {
      const [devices, session] = await Promise.all([
        listDevices(),
        getAccessSession(),
      ]);
      if (!isCurrent()) return;
      this.devices = devices.devices;
      this.legacyBearerSeen = devices.legacyBearerSeen;
      this.session = session;
      this.errorMessage = undefined;
    } catch (error) {
      if (isCurrent()) this.errorMessage = describeAccessError(error);
    } finally {
      if (isCurrent()) this.loading = false;
    }
  }

  /** Runs a mutation, then reloads; failures surface in the page banner. */
  async #mutate(action: () => Promise<unknown>): Promise<boolean> {
    try {
      await action();
      this.errorMessage = undefined;
      await this.load();
      return true;
    } catch (error) {
      this.errorMessage = describeAccessError(error);
      return false;
    }
  }

  rename(id: string, name: string): Promise<boolean> {
    return this.#mutate(() => renameDevice(id, name));
  }

  /** Revokes an active device or dismisses an expired one. */
  revoke(id: string): Promise<boolean> {
    return this.#mutate(() => revokeDevice(id));
  }

  revokeOthers(): Promise<boolean> {
    return this.#mutate(() => revokeAllDevices(true));
  }

  /** Throws so the pairing dialog can show the error inline. */
  async createPairing(): Promise<PairingCode> {
    this.pairing = await createPairingCode("mobile");
    return this.pairing;
  }
}
