import {
  activityUpdatedEventSchema,
  isActivityRunning,
  type Activity,
} from "@nervekit/contracts/activity";
import { protocolRequest } from "$lib/application/startup/workbench-connection";
import { onEvent } from "$lib/application/events/workbench-event-bus";
import {
  ActivityController,
  type ActivityStartedInput,
  type ActivityNoticeInput,
  type LocalActivityHandle,
  type LocalActivityInput,
} from "./activity-controller";
export type {
  ActivityStartedInput,
  ActivityStartedObserver,
  ActivityNoticeInput,
} from "./activity-controller";

/** Client-run work: progress through `update`, the outcome (and its Undo) through `finish`. */
export type LocalWorkHandle = Omit<LocalActivityHandle, "finish"> & {
  finish(
    result: Parameters<LocalActivityHandle["finish"]>[0] & {
      /** Offered on the finished entry when it succeeded. */
      undo?: () => void;
    },
  ): void;
};
/** Cancel while running, Undo once done; kept outside the entry so it stays plain data. */
const localHandlers = new SvelteMap<
  string,
  { cancel?: () => void; undo?: () => void }
>();
import { toast } from "svelte-sonner";
import { SvelteMap } from "svelte/reactivity";
import { ActivityAttention } from "./activity-attention";
import { updateActivityReadIds } from "./activity-read-state";
import { setActivityNoticeSink } from "$lib/application/notifications/activity-notices";
const attention = new ActivityAttention();
const state = $state<{
  activities: Activity[];
  error?: string;
  unseenFailure: boolean;
  open: boolean;
  readIds: Set<string>;
}>({ activities: [], unseenFailure: false, open: false, readIds: new Set() });
const controller = new ActivityController({
  list: async () =>
    (await protocolRequest("activity.list", {})).result.activities,
  subscribe: (handler) =>
    onEvent("activity.updated", (event) => {
      const parsed = activityUpdatedEventSchema.safeParse(event.data);
      if (parsed.success) handler(parsed.data);
    }),
  changed: (activities) => {
    state.activities = activities;
    state.readIds = updateActivityReadIds(state.readIds, activities);
    state.unseenFailure = attention.update(activities, state.open);
    state.error = undefined;
  },
  baseline: (activities) => {
    // Only the first successful daemon snapshot establishes pre-existing work.
    // An empty snapshot counts too; client notices never establish a baseline.
    markRead(
      activities
        .filter((entry) => !isActivityRunning(entry))
        .map((entry) => entry.id),
    );
  },
  error: (error) => {
    state.error =
      error instanceof Error ? error.message : "Could not load activities.";
  },
  failed: (activity) => {
    // Maintenance already announces through its existing Settings controller.
    if (state.open || activity.kind.startsWith("maintenance.")) return;
    toast.error(activity.title, {
      description: activity.error?.message ?? activity.message,
      action: {
        label: "View activity",
        onClick: () => activityInbox.setOpen(true),
      },
    });
  },
});
function markRead(ids: readonly string[]): void {
  state.readIds = updateActivityReadIds(state.readIds, state.activities, ids);
}
async function action(
  kind: "cancel" | "retry" | "dismiss",
  activityId: string,
): Promise<void> {
  if (controller.isClientNotice(activityId)) {
    if (kind === "dismiss") {
      controller.dismissLocal(activityId);
      localHandlers.delete(activityId);
      state.error = undefined;
    } else if (kind === "cancel" && localHandlers.get(activityId)?.cancel) {
      localHandlers.get(activityId)!.cancel!();
      state.error = undefined;
    } else state.error = "Action unavailable.";
    return;
  }
  // A delayed action for an already replaced/dismissed local notice is local too.
  if (activityId.startsWith("client-notice:")) return;
  try {
    const response = await protocolRequest(`activity.${kind}`, { activityId });
    if ("accepted" in response.result && !response.result.accepted)
      throw new Error(response.result.reason ?? "Action unavailable.");
    if (kind === "dismiss") controller.dismissLocal(activityId);
    state.error = undefined;
  } catch (error) {
    state.error =
      error instanceof Error ? error.message : "Activity action failed.";
  }
}
export const activityInbox = {
  get activities() {
    return state.activities;
  },
  get open() {
    return state.open;
  },
  setOpen: (open: boolean) => {
    state.open = open;
    if (open) activityInbox.opened();
  },
  get error() {
    return state.error;
  },
  get readIds(): ReadonlySet<string> {
    return state.readIds;
  },
  markRead,
  get unseenFailure() {
    return state.unseenFailure;
  },
  notify: (input: ActivityNoticeInput): void => controller.notify(input),
  /**
   * Starts client-run work in Activity (and the bell island). `cancel` backs
   * the Cancel action while it runs.
   */
  startLocal(
    input: Omit<LocalActivityInput, "cancellable">,
    cancel?: () => void,
  ): LocalWorkHandle {
    const handle = controller.startLocal({
      ...input,
      cancellable: Boolean(cancel),
    });
    if (cancel) localHandlers.set(handle.id, { cancel });
    return {
      id: handle.id,
      update: (change) => handle.update(change),
      finish: ({ undo, ...result }) => {
        handle.finish(result);
        if (result.status === "succeeded" && undo)
          localHandlers.set(handle.id, { undo });
        else localHandlers.delete(handle.id);
      },
    };
  },
  /** Undo for finished client work, while it is still offered. */
  undoFor(activityId: string): (() => void) | undefined {
    return localHandlers.get(activityId)?.undo;
  },
  /** Runs Undo once; the entry no longer offers it afterwards. */
  undo(activityId: string): void {
    const undo = localHandlers.get(activityId)?.undo;
    localHandlers.delete(activityId);
    undo?.();
  },
  observeStarted: (input: ActivityStartedInput) =>
    controller.observeStarted(input),
  start: () => {
    controller.start();
    setActivityNoticeSink((notice) => controller.notify(notice));
  },
  reconnect: () => controller.refresh(),
  dispose: () => {
    setActivityNoticeSink(undefined);
    controller.dispose();
  },
  opened: () => {
    state.unseenFailure = attention.update(state.activities, true);
    void controller.refresh();
  },
  action,
  deleteConversations: async (conversationIds: string[]): Promise<void> => {
    try {
      await protocolRequest("activity.deleteConversation", {
        conversationIds,
      });
      await controller.refresh();
      state.error = undefined;
    } catch (error) {
      state.error =
        error instanceof Error
          ? error.message
          : "Could not delete conversations.";
    }
  },
  clear: async () => {
    // Client feedback can always be cleared, even if the daemon is unavailable.
    controller.clearClientNotices();
    if (!state.activities.some((entry) => !isActivityRunning(entry))) {
      state.error = undefined;
      return;
    }
    try {
      await protocolRequest("activity.clear", {});
      controller.clearLocal();
      state.error = undefined;
    } catch (error) {
      state.error =
        error instanceof Error ? error.message : "Could not clear activities.";
    }
  },
};
