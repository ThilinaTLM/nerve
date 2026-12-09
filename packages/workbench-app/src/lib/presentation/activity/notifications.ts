import { isActivityRunning, type Activity } from "@nervekit/contracts/activity";
import type { ConversationSummary } from "@nervekit/contracts/core";

export type NotificationKind =
  | "attention"
  | "running"
  | "failed"
  | "cancelled"
  | "succeeded";
/** What an item is about; the popover shows it as the entry's icon. */
export type NotificationSource =
  | "approval"
  | "question"
  | "plan"
  | "configuration"
  | "conversation"
  | "conversations"
  | "git"
  | "download"
  | "maintenance"
  | "files"
  | "background"
  | "other";
export type NotificationChild = {
  id: string;
  title: string;
  status: "done" | "running" | "queued" | "failed";
};
export type NotificationAction = {
  label: string;
  intent: "open" | "cancel" | "retry" | "settings";
};
export type NotificationItem = {
  id: string;
  kind: NotificationKind;
  source: NotificationSource;
  title: string;
  /** Muted line: repo, or project · conversation. */
  context: string;
  /** Error text shown (clamped) under the context. */
  detail?: string;
  /** Start time while running, otherwise when it finished or began waiting. */
  at: string;
  progress?: { completed: number; total: number };
  children: NotificationChild[];
  action?: NotificationAction;
  unread: boolean;
  /** Present when the item navigates to a conversation. */
  conversationId?: string;
  /** Lists under "Needs attention" without being a request for input. */
  needsAttention?: boolean;
  unreadableConversations?: Activity["unreadableConversations"];
  /** User settings page the item points to. */
  settingsPage?: string;
};

/** What a conversation item says: input required, failed/interrupted, or finished. */
export type ConversationAttentionItemKind = "attention" | "failed" | "finished";

/** A conversation needing the user or holding an unseen result. */
export type NeedsYouInput = {
  id: string;
  kind: ConversationAttentionItemKind;
  /** Event title, e.g. "Approval needed" or "Agent failed". */
  title: string;
  conversationId: string;
  conversationTitle: string;
  projectId?: string;
  projectName?: string;
  at: string;
  /** What the conversation waits for, when it waits for input. */
  pendingInput?: NonNullable<ConversationSummary["pendingInput"]>["kind"];
};

export type NotificationInput = {
  activities: readonly Activity[];
  needsYou: readonly NeedsYouInput[];
  activeProjectId?: string;
  readIds: ReadonlySet<string>;
};

/** Needs attention first, then running, then finished. */
export function notificationRank(
  item: Pick<NotificationItem, "kind" | "needsAttention">,
): number {
  return item.kind === "attention" || item.needsAttention
    ? 0
    : item.kind === "running"
      ? 1
      : 2;
}

const isFailure = (activity: Activity) =>
  activity.status === "failed" || activity.status === "interrupted";

function repositoryName(path: string | undefined): string | undefined {
  // "." is the project root; the project name already covers it.
  const name = path?.split(/[\\/]/).filter(Boolean).pop();
  return name === "." ? undefined : name;
}

export type UnreadableConversationEntry = NonNullable<
  Activity["unreadableConversations"]
>[number];
export type UnreadableConversationGroup = {
  key: string;
  projectName: string;
  entries: UnreadableConversationEntry[];
};

/** Groups by project in first-seen order; `sharedError` is set when every entry failed the same way, so it can be shown once. */
export function groupUnreadableConversations(
  entries: readonly UnreadableConversationEntry[],
): { sharedError?: string; groups: UnreadableConversationGroup[] } {
  const groups = new Map<string, UnreadableConversationGroup>();
  for (const entry of entries) {
    const key = entry.projectId || entry.projectName;
    let group = groups.get(key);
    if (!group) {
      group = {
        key,
        projectName: entry.projectName || entry.projectId || "Unknown project",
        entries: [],
      };
      groups.set(key, group);
    }
    group.entries.push(entry);
  }
  const first = entries[0]?.error;
  return {
    sharedError:
      entries.length > 1 && entries.every((entry) => entry.error === first)
        ? first
        : undefined,
    groups: [...groups.values()],
  };
}

/** Muted list-row line naming the affected projects, e.g. "PPlied, aegira +1 more". */
function unreadableContext(
  entries: readonly UnreadableConversationEntry[],
): string {
  const names = groupUnreadableConversations(entries).groups.map(
    (group) => group.projectName,
  );
  const shown = names.slice(0, 2).join(", ");
  return names.length > 2 ? `${shown} +${names.length - 2} more` : shown;
}

const sourceByPrefix: Record<string, NotificationSource> = {
  git: "git",
  packs: "download",
  maintenance: "maintenance",
  files: "files",
  "background-job": "background",
};

function activitySource(activity: Activity): NotificationSource {
  if (activity.unreadableConversations?.length) return "conversations";
  return sourceByPrefix[activity.kind.split(".")[0] ?? ""] ?? "other";
}

const inputSources: Record<
  NonNullable<NeedsYouInput["pendingInput"]>,
  NotificationSource
> = {
  approval: "approval",
  user_input: "question",
  plan_review: "plan",
  configuration_blocked: "configuration",
};

/** Context segments the title already names ("Couldn't read api" · "api") are dropped. */
function notInTitle(title: string) {
  return (segment: string | undefined): segment is string =>
    !!segment &&
    !new RegExp(
      `(^|[^\\p{L}\\p{N}])${segment.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}($|[^\\p{L}\\p{N}])`,
      "iu",
    ).test(title);
}

function childStatus(activity: Activity): NotificationChild["status"] {
  if (activity.status === "succeeded") return "done";
  if (activity.status === "queued") return "queued";
  if (activity.status === "running") return "running";
  return "failed";
}

function activityItem(
  activity: Activity,
  children: Activity[],
  input: NotificationInput,
): NotificationItem {
  const running = isActivityRunning(activity);
  const scope = activity.scope;
  const projectName =
    scope?.projectId && scope.projectId === input.activeProjectId
      ? undefined
      : (scope?.projectName ?? scope?.projectId);
  const finishedChildren = children.filter(
    (child) => child.status === "succeeded",
  ).length;
  const context = activity.unreadableConversations?.length
    ? unreadableContext(activity.unreadableConversations)
    : [
        projectName,
        repositoryName(scope?.repositoryPath),
        running ? (activity.phase ?? activity.message) : undefined,
        running && children.length
          ? `${finishedChildren} of ${children.length}`
          : undefined,
      ]
        .filter(notInTitle(activity.title))
        .join(" · ");
  const progress =
    activity.progress ??
    (children.length
      ? { completed: finishedChildren, total: children.length }
      : undefined);
  const action: NotificationAction | undefined =
    running && activity.actions.cancel
      ? { label: "Stop", intent: "cancel" }
      : activity.actions.retry
        ? { label: "Retry", intent: "retry" }
        : activity.settingsPage
          ? { label: "Open settings", intent: "settings" }
          : undefined;
  return {
    id: activity.id,
    unreadableConversations: activity.unreadableConversations,
    settingsPage: activity.settingsPage,
    source: activitySource(activity),
    // A settings link means "fix it there" only when the work failed; a
    // finished download that links to its settings is just finished.
    needsAttention:
      !!activity.notice ||
      !!activity.unreadableConversations?.length ||
      (!!activity.settingsPage && isFailure(activity)),
    kind: running
      ? "running"
      : isFailure(activity)
        ? "failed"
        : activity.status === "cancelled"
          ? "cancelled"
          : "succeeded",
    title: activity.title,
    context,
    detail: activity.unreadableConversations?.length
      ? groupUnreadableConversations(activity.unreadableConversations)
          .sharedError
      : isFailure(activity)
        ? (activity.error?.message ?? activity.message)
        : undefined,
    at: running
      ? activity.startedAt
      : (activity.finishedAt ?? activity.updatedAt),
    progress: running ? progress : undefined,
    children: children.map((child) => ({
      id: child.id,
      title: child.title,
      status: childStatus(child),
    })),
    action,
    unread: !running && !input.readIds.has(activity.id),
  };
}

export function buildNotifications(
  input: NotificationInput,
): NotificationItem[] {
  const ids = new Set(input.activities.map((activity) => activity.id));
  const childrenByParent = new Map<string, Activity[]>();
  for (const activity of input.activities) {
    if (!activity.parentId || !ids.has(activity.parentId)) continue;
    const siblings = childrenByParent.get(activity.parentId) ?? [];
    siblings.push(activity);
    childrenByParent.set(activity.parentId, siblings);
  }
  const attention = input.needsYou.map((entry): NotificationItem => {
    const id = `${entry.kind}:${entry.id}`;
    return {
      id,
      kind:
        entry.kind === "attention"
          ? "attention"
          : entry.kind === "failed"
            ? "failed"
            : "succeeded",
      source:
        entry.kind === "attention" && entry.pendingInput
          ? inputSources[entry.pendingInput]
          : "conversation",
      title: entry.title,
      context: [
        entry.projectId === input.activeProjectId
          ? undefined
          : entry.projectName,
        entry.conversationTitle,
      ]
        .filter(Boolean)
        .join(" · "),
      at: entry.at,
      children: [],
      action: { label: "Open", intent: "open" },
      unread: !input.readIds.has(id),
      conversationId: entry.conversationId,
      needsAttention: entry.kind !== "finished",
    };
  });
  const activities = input.activities
    // Children appear only under their parent, never at the top level.
    .filter((activity) => !activity.parentId)
    .map((activity) =>
      activityItem(activity, childrenByParent.get(activity.id) ?? [], input),
    );
  return [...attention, ...activities].sort(
    (a, b) =>
      notificationRank(a) - notificationRank(b) ||
      Date.parse(b.at) - Date.parse(a.at),
  );
}

/** Elapsed for running work, otherwise how long ago the item happened. */
export function notificationTime(item: NotificationItem, now: number): string {
  const seconds = Math.max(0, Math.floor((now - Date.parse(item.at)) / 1000));
  if (item.kind === "running")
    return seconds < 60
      ? `${seconds}s`
      : `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
  if (seconds < 60) return "now";
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)}h`;
  return `${Math.floor(seconds / 86_400)}d`;
}
