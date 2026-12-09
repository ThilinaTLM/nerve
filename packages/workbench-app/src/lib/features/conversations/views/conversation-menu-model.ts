import type { ContextMenuItem } from "@nervekit/ui-kit/components/composites/context-menu-list";

import type { ConversationEntry } from "$lib/presentation/view-models/conversation";
import type {
  TranscriptMenuTarget,
  TranscriptSelection,
} from "$lib/presentation/conversations";
import type {
  MessageActionsCapability,
  ReadAloudAction,
} from "$lib/presentation/context.svelte";
import type { ToolCallTranscriptRecord } from "$lib/presentation/state/tool-types";
import type { TranscriptItem } from "$lib/presentation/state/transcript-types";

/** Where the reading of one message stands. */
export type MessageReadingState = {
  status: "idle" | "preparing" | "reading" | "failed";
  /** Why the last reading of the message failed (`failed`). */
  error?: string;
};

/**
 * Read aloud for assistant messages. Leave it out where read aloud cannot be
 * set up (the phone while it is off); see `readAloudOffered`.
 */
export type ReadAloudMenuHandlers = {
  /** False until read aloud is on with a model installed: the item opens Settings instead. */
  ready: boolean;
  /** Reactive: the reading of this message. */
  stateOf: (messageId: string) => MessageReadingState;
  /** Reads the selection, or the whole message when nothing is selected. */
  read: (
    content: { text: string; markdown?: string },
    messageId: string,
  ) => void;
  stop: () => void;
  openSettings: () => void;
};

export type ConversationMenuHandlers = {
  copyText: (text: string, label?: string) => void | Promise<void>;
  quoteInComposer: (text: string) => void;
  onNavigateToEntry?: (entryId: string | undefined) => void;
  onEditEntry?: (entry: ConversationEntry) => void;
  onForkFromEntry?: (entryId: string) => void;
  onOpenHistory?: () => void;
  /** Work is running, so rewinding or editing earlier messages is blocked. */
  rewindLocked?: boolean;
  readAloud?: ReadAloudMenuHandlers;
};

type ConversationMenuContext = ConversationMenuHandlers & {
  treeEntriesById: Map<string, ConversationEntry>;
};

type TargetDetails = {
  content?: string;
  id?: string;
  idLabel?: string;
  quote?: string;
  entryId?: string;
  entry?: ConversationEntry;
};

function baseEntryId(id: string | undefined): string | undefined {
  if (!id) return undefined;
  return id.split(":thinking:")[0];
}

function formatValue(value: unknown): string | undefined {
  if (value === undefined || value === null) return undefined;
  if (typeof value === "string") return value.trim() || undefined;
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}

function joinDetails(parts: Array<string | undefined>): string | undefined {
  const content = parts.filter((part): part is string => Boolean(part?.trim()));
  return content.length > 0 ? content.join("\n") : undefined;
}

function toolCallContent(call: ToolCallTranscriptRecord): string {
  const args = formatValue(call.argsPreview);
  const result = formatValue(call.resultPreview);
  return (
    joinDetails([
      call.toolName,
      args ? `Arguments:\n${args}` : undefined,
      result ? `Result:\n${result}` : undefined,
      call.error ? `Error:\n${call.error}` : undefined,
    ]) ?? call.toolName
  );
}

function targetDetails(
  target: TranscriptMenuTarget,
  treeEntriesById: Map<string, ConversationEntry>,
): TargetDetails {
  switch (target.kind) {
    case "message":
    case "thinking": {
      const entryId = baseEntryId(target.item.id);
      const entry = entryId ? treeEntriesById.get(entryId) : undefined;
      return {
        content: target.item.text,
        id: target.item.id,
        idLabel: "message id",
        quote: target.item.text,
        entryId: entry ? entryId : undefined,
        entry,
      };
    }
    case "tool":
      return {
        content: toolCallContent(target.toolCall),
        id: target.toolCall.id,
        idLabel: "tool id",
        entryId: target.anchorEntryId,
      };
    case "tool_draft":
      return {};
    case "tool_group":
      return {
        content: target.calls.map(toolCallContent).join("\n\n"),
        entryId: target.anchorEntryId,
      };
    case "tool_result_error":
      return {
        content: joinDetails([target.toolName, target.error]),
      };
    case "run_status":
      return {
        content: joinDetails([
          `Run ${target.notice.state.replaceAll("_", " ")}`,
          target.notice.errorMessage,
        ]),
        id: target.notice.runId,
        idLabel: "run id",
      };
    case "compaction":
      return {
        content: joinDetails([
          `Compaction ${target.notice.state}`,
          target.notice.summary,
          target.notice.text,
          target.notice.errorMessage,
        ]),
        id: target.notice.id,
        idLabel: "compaction id",
      };
    case "task_result": {
      const noun = target.notice.taskKind === "launch" ? "Launch" : "Task";
      return {
        content: joinDetails([
          target.notice.taskName
            ? `${noun}: ${target.notice.taskName}`
            : `${noun} update`,
          target.notice.commandPreview ??
            (target.notice.taskKind === "launch"
              ? target.notice.command
              : undefined),
          target.notice.status ? `Status: ${target.notice.status}` : undefined,
          target.notice.exitCode !== undefined
            ? `Exit: ${target.notice.exitCode}`
            : undefined,
          target.notice.signal ? `Signal: ${target.notice.signal}` : undefined,
        ]),
        id: target.notice.taskId ?? target.notice.entryId,
        idLabel: target.notice.taskId
          ? target.notice.taskKind === "launch"
            ? "run id"
            : "task id"
          : "entry id",
      };
    }
    case "system_event":
      return {
        content: joinDetails([target.notice.summary, target.notice.text]),
        id: target.notice.entryId,
        idLabel: "entry id",
      };
    case "queued_prompt":
      return {
        content: target.prompt.text,
        id: target.prompt.id,
        idLabel: "queued prompt id",
      };
  }
}

/** Prefix Markdown as a blockquote, dropping surrounding blank lines. */
export function quoteMarkdown(text: string): string {
  const lines = text.replace(/\s+$/, "").split("\n");
  while (lines.length > 0 && !lines[0]?.trim()) lines.shift();
  return lines
    .map((line) => (line.trim() ? `> ${line.trimEnd()}` : ">"))
    .join("\n");
}

function grouped(groups: ContextMenuItem[][]): ContextMenuItem[] {
  const nonEmpty = groups.filter((group) => group.length > 0);
  return nonEmpty.flatMap((group, index) =>
    index === 0
      ? group
      : [{ type: "separator" } satisfies ContextMenuItem, ...group],
  );
}

function readAloudMenuItem(
  target: TranscriptMenuTarget,
  selected: TranscriptSelection | undefined,
  readAloud: ReadAloudMenuHandlers | undefined,
): ContextMenuItem | undefined {
  if (!readAloud || target.kind !== "message") return undefined;
  if (target.item.role !== "assistant") return undefined;
  // Only saved messages are read: a streaming one is incomplete and has no
  // entry id yet, so its reading could not be tracked once it is saved.
  const messageId = target.item.id;
  if (!messageId) {
    return readAloud.ready
      ? { label: "Read aloud", disabled: true, onSelect: () => {} }
      : undefined;
  }
  if (isReading(readAloud.stateOf(messageId))) {
    return { label: "Stop reading", onSelect: readAloud.stop };
  }
  if (!readAloud.ready) {
    return { label: "Set up read aloud", onSelect: readAloud.openSettings };
  }
  const selection = selected?.text.trim() ? selected : undefined;
  const text = target.item.text;
  return {
    label: "Read aloud",
    disabled: !selection && !text.trim(),
    onSelect: () =>
      readAloud.read(selection ?? { text, markdown: text }, messageId),
  };
}

function isReading(state: MessageReadingState): boolean {
  return state.status === "preparing" || state.status === "reading";
}

/**
 * Whether read aloud is offered at all: always on desktop, where an item that
 * is not set up yet opens its settings; on the phone only once it is on, since
 * it is set up from desktop settings.
 */
export function readAloudOffered(ready: boolean, phone: boolean): boolean {
  return ready || !phone;
}

/** The speaker under an assistant message; undefined hides it. */
export function messageReadAloudAction(
  item: TranscriptItem,
  readAloud: ReadAloudMenuHandlers | undefined,
): ReadAloudAction | undefined {
  if (!readAloud || item.role !== "assistant") return undefined;
  if (!readAloud.ready) {
    return { status: "setup", activate: readAloud.openSettings };
  }
  const messageId = item.id;
  const text = item.text;
  // Saved messages only, as in the menu (see `readAloudMenuItem`).
  if (!messageId || !text.trim()) {
    return { status: "idle", disabled: true, activate: () => {} };
  }
  const state = readAloud.stateOf(messageId);
  switch (state.status) {
    case "preparing":
      return { status: "preparing", activate: readAloud.stop };
    case "reading":
      return { status: "reading", activate: readAloud.stop };
    case "failed":
      return {
        status: "failed",
        error: state.error,
        activate: readAloud.openSettings,
      };
    case "idle":
      return {
        status: "idle",
        activate: () => readAloud.read({ text, markdown: text }, messageId),
      };
  }
}

/**
 * The action row under a finished assistant message: the menu's Copy content,
 * Quote and Read aloud for the whole message. `readAloud` is read on each
 * call, so the row follows the settings.
 */
export function messageActionsModel(handlers: {
  copyText: (text: string) => Promise<boolean>;
  quoteInComposer: (text: string) => void;
  readAloud: () => ReadAloudMenuHandlers | undefined;
}): MessageActionsCapability {
  return {
    copy: (item) =>
      item.text.trim() ? handlers.copyText(item.text) : Promise.resolve(false),
    quote: (item) => {
      if (item.text.trim()) handlers.quoteInComposer(item.text);
    },
    readAloud: (item) => messageReadAloudAction(item, handlers.readAloud()),
  };
}

export function transcriptMenuModel(
  target: TranscriptMenuTarget,
  selected: TranscriptSelection | undefined,
  context: ConversationMenuContext,
): ContextMenuItem[] {
  const details = targetDetails(target, context.treeEntriesById);
  const content = details.content?.trim() ? details.content : undefined;
  const selection = selected?.text.trim() ? selected.text : undefined;
  const selectionQuote = selected?.markdown.trim()
    ? selected.markdown
    : selection;

  const copyGroup: ContextMenuItem[] = [
    {
      label: "Copy selection",
      disabled: !selection,
      onSelect: () => {
        if (selection) void context.copyText(selection, "selection");
      },
    },
    {
      label: "Copy content",
      disabled: !content,
      onSelect: () => {
        if (content) void context.copyText(content, "content");
      },
    },
  ];
  if (details.quote?.trim()) {
    copyGroup.push({
      label: selection ? "Quote selection" : "Quote",
      onSelect: () =>
        context.quoteInComposer(selectionQuote ?? details.quote ?? ""),
    });
  }

  const actionGroup: ContextMenuItem[] = [];
  if (target.kind === "tool_group") {
    actionGroup.push({
      label: target.open ? "Collapse group" : "Expand group",
      onSelect: target.onToggle,
    });
  }
  const readAloudItem = readAloudMenuItem(target, selected, context.readAloud);
  if (readAloudItem) actionGroup.push(readAloudItem);
  if (
    target.kind === "message" &&
    details.entry?.role === "user" &&
    context.onEditEntry
  ) {
    actionGroup.push({
      label: "Edit message",
      disabled: context.rewindLocked,
      onSelect: () => context.onEditEntry?.(details.entry as ConversationEntry),
    });
  }
  if (target.kind === "queued_prompt") {
    actionGroup.push(
      {
        label: "Force push all queued prompts",
        disabled: target.busy || !target.canForcePush,
        onSelect: target.onForcePush,
      },
      {
        label: "Edit prompt",
        disabled: target.busy || !target.canEdit,
        onSelect: target.onEdit,
      },
      {
        label: "Discard",
        destructive: true,
        disabled: target.busy || !target.canDiscard,
        onSelect: target.onDiscard,
      },
    );
  }
  if (details.entryId && context.onNavigateToEntry) {
    actionGroup.push({
      label: "Rewind to here",
      disabled: context.rewindLocked,
      onSelect: () => context.onNavigateToEntry?.(details.entryId),
    });
  }
  if (details.entryId && context.onForkFromEntry) {
    actionGroup.push({
      label: "Fork from here",
      disabled: context.rewindLocked,
      onSelect: () => context.onForkFromEntry?.(details.entryId as string),
    });
  }

  const metadataGroup: ContextMenuItem[] = [];
  if (details.id) {
    metadataGroup.push({
      label: "Copy ID",
      onSelect: () =>
        void context.copyText(details.id ?? "", details.idLabel ?? "id"),
    });
  }
  if (context.onOpenHistory) {
    metadataGroup.push({
      label: "History",
      onSelect: context.onOpenHistory,
    });
  }

  return grouped([copyGroup, actionGroup, metadataGroup]);
}
