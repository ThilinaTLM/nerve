import type { StatusTone } from "@nervekit/ui-kit/display/status";
import { taskTone } from "@nervekit/ui-kit/display/status";
import type { TaskResultNotice } from "../../state/transcript-types";
import type { CardGlyph } from "../../cards/card-presentation";
import type { NoticeChip, TranscriptNoticeModel } from "./notice-presentation";

type EventVocabulary = {
  tone: StatusTone;
  glyph: CardGlyph;
  /** Snake-case event, shown after the task noun: `task_failed`, `launch_failed`. */
  event: string;
  /** Task statuses this event already communicates through its name. */
  impliedStatuses: readonly string[];
};

/**
 * Tone comes from the event, not `taskTone(status)`: that helper deliberately
 * mutes finished tasks for panel lists, which is wrong for a one-shot
 * completion notice in the transcript.
 */
function vocabularyFor(notice: TaskResultNotice): EventVocabulary {
  switch (notice.event) {
    case "ready":
      return {
        tone: "info",
        glyph: "bell-ring",
        event: "ready",
        impliedStatuses: ["ready", "running"],
      };
    case "completed":
      return notice.exitCode !== undefined &&
        notice.exitCode !== null &&
        notice.exitCode !== 0
        ? {
            tone: "destructive",
            glyph: "bell-dot",
            event: "exited",
            impliedStatuses: ["completed", "exited", "stopped", "failed"],
          }
        : {
            tone: "success",
            glyph: "bell",
            event: "completed",
            impliedStatuses: ["completed", "exited", "stopped"],
          };
    case "failed":
      return {
        tone: "destructive",
        glyph: "bell-dot",
        event: "failed",
        impliedStatuses: ["failed"],
      };
    case "timed_out":
    case "ready_timeout":
      return {
        tone: "destructive",
        glyph: "bell-dot",
        event: "timed_out",
        impliedStatuses: ["timed_out", "running", "ready"],
      };
    case "interrupted":
      return {
        tone: "warning",
        glyph: "bell-dot",
        event: "interrupted",
        impliedStatuses: ["interrupted"],
      };
    case "cancelled":
      return {
        tone: "warning",
        glyph: "bell-dot",
        event: "cancelled",
        impliedStatuses: ["cancelled", "stopped", "aborted"],
      };
    default:
      return {
        tone: "neutral",
        glyph: "bell",
        event: "update",
        impliedStatuses: [],
      };
  }
}

function chipsFor(
  notice: TaskResultNotice,
  implied: readonly string[],
): NoticeChip[] {
  const chips: NoticeChip[] = [];
  if (notice.exitCode !== undefined && notice.exitCode !== null) {
    // A clean exit is the expected outcome, so only a failure takes colour.
    chips.push({
      text: `exit ${notice.exitCode}`,
      ...(notice.exitCode === 0 ? {} : { tone: "destructive" as const }),
    });
  } else if (notice.signal) {
    chips.push({ text: `signal ${notice.signal}`, tone: "warning" });
  }
  // Only surface the raw status when it says something the name does not.
  if (notice.status && !implied.includes(notice.status)) {
    chips.push({ text: notice.status, tone: taskTone(notice.status) });
  }
  if (notice.groupName) chips.push({ text: `group ${notice.groupName}` });
  return chips;
}

/** What a launch notice's run has become since; `undefined` when unknown. */
export type LaunchRunState = {
  /** The run is no longer listed, so it cannot be opened. */
  removed: boolean;
  /** Status of the newest later run of the same launch, if there is one. */
  newerRunStatus?: string;
};

/** Launch output preview: the combined log's `[stdout]`/`[stderr]` markers are dropped. */
export function launchOutputPreview(output: string): string {
  return output
    .split("\n")
    .filter((line) => !/^\[(?:stdout|stderr)\]$/.test(line))
    .join("\n");
}

const ACTIVE_LAUNCH_STATUSES = new Set(["starting", "running", "ready"]);

function newerRunChip(status: string): NoticeChip {
  return {
    text: `newer run ${status.replace(/_/g, " ")}`,
    tone: ACTIVE_LAUNCH_STATUSES.has(status) ? "info" : taskTone(status),
  };
}

export function taskResultNoticeModel(
  notice: TaskResultNotice,
  options: {
    onOpenTask?: (taskId: string) => void;
    launchRun?: LaunchRunState;
  } = {},
): TranscriptNoticeModel {
  const vocabulary = vocabularyFor(notice);
  const launch = notice.taskKind === "launch";
  const noun = launch ? "launch" : "task";
  const spoken = `${noun} ${vocabulary.event.replace(/_/g, " ")}`;
  const taskId = notice.taskId;
  const onOpenTask = options.onOpenTask;
  const name = notice.taskName ?? notice.groupName;
  const command = notice.command?.trim();
  const commandPreview = notice.commandPreview?.trim();
  const commandIsMultiline = command?.includes("\n") ?? false;
  const inlineCommand = commandIsMultiline
    ? undefined
    : (commandPreview ?? command);
  const chips = chipsFor(notice, vocabulary.impliedStatuses);
  if (launch && name && inlineCommand)
    chips.push({ text: inlineCommand, mono: true });
  if (launch && options.launchRun?.newerRunStatus)
    chips.push(newerRunChip(options.launchRun.newerRunStatus));
  const arg = launch
    ? (name ?? inlineCommand)
    : (inlineCommand ?? name ?? (command ? "background task" : undefined));
  const label = launch
    ? `${spoken[0]!.toUpperCase()}${spoken.slice(1)}`
    : `Background ${spoken}`;
  const openable =
    Boolean(taskId && onOpenTask) && !(launch && options.launchRun?.removed);
  return {
    kind: noun,
    tone: vocabulary.tone,
    glyph: vocabulary.glyph,
    badge: `${noun}_${vocabulary.event}`,
    arg,
    statusLabel: name ? `${label}: ${name}` : label,
    chips,
    action:
      openable && taskId && onOpenTask
        ? {
            label: launch ? "Open launch" : "Open task",
            ariaLabel: `Open ${noun} ${name ?? taskId}`,
            onClick: () => onOpenTask(taskId),
          }
        : undefined,
  };
}
