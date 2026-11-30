import type { AccessAuditEvent } from "@nervekit/contracts/access";
import { onEvent } from "$lib/application/events/workbench-event-bus";
import { ControllerLifecycle } from "$lib/platform/lifecycle/controller-lifecycle";
import { clearAuditEvents, listAuditEvents } from "../api/access.api";
import {
  activityPage,
  activityRequestLimit,
  FIRST_ACTIVITY_PAGE,
  MAX_ACTIVITY_EVENTS,
  MORE_ACTIVITY_PAGE,
} from "./access-activity";
import { describeAccessError } from "./access-errors";

/** State behind Settings → Remote access › Recent activity. */
export class AccessActivityController {
  events = $state<AccessAuditEvent[]>([]);
  hasMore = $state(false);
  loading = $state(true);
  busy = $state(false);
  errorMessage = $state<string | undefined>();
  #shown = FIRST_ACTIVITY_PAGE;
  #life = new ControllerLifecycle();

  start(): void {
    this.#shown = FIRST_ACTIVITY_PAGE;
    this.#life.restart((scope) => {
      void this.load();
      const refresh = () => void this.load();
      scope.onDispose(onEvent("access.device_paired", refresh));
      scope.onDispose(onEvent("access.device_revoked", refresh));
      scope.onDispose(onEvent("access.passkeys_changed", refresh));
    });
  }

  dispose(): void {
    this.#life.dispose();
  }

  async load(): Promise<void> {
    const isCurrent = this.#life.capture();
    const shown = this.#shown;
    try {
      const fetched = await listAuditEvents(activityRequestLimit(shown));
      if (!isCurrent()) return;
      const page = activityPage(fetched, shown);
      this.events = page.events;
      this.hasMore = page.hasMore;
      this.errorMessage = undefined;
    } catch (error) {
      if (isCurrent()) this.errorMessage = describeAccessError(error);
    } finally {
      if (isCurrent()) this.loading = false;
    }
  }

  async showMore(): Promise<void> {
    this.#shown = Math.min(
      this.#shown + MORE_ACTIVITY_PAGE,
      MAX_ACTIVITY_EVENTS,
    );
    this.busy = true;
    try {
      await this.load();
    } finally {
      this.busy = false;
    }
  }

  async clear(): Promise<void> {
    this.busy = true;
    try {
      await clearAuditEvents();
      this.#shown = FIRST_ACTIVITY_PAGE;
      await this.load();
    } catch (error) {
      this.errorMessage = describeAccessError(error);
    } finally {
      this.busy = false;
    }
  }
}
