import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { ContextMenuItem } from "@nervekit/ui-kit/components/composites/context-menu-list";
import type {
  TranscriptMenuTarget,
  TranscriptSelection,
} from "$lib/presentation/conversations";
import type { ConversationEntry } from "$lib/presentation/view-models/conversation";
import { transcriptMenuModel } from "./conversation-menu-model";

const entry = {
  id: "e1",
  conversationId: "c1",
  role: "user",
  kind: "message",
  text: "Hello",
  createdAt: "2026-11-07T00:00:00.000Z",
} as ConversationEntry;
const target = {
  kind: "message",
  item: { id: "e1", text: "Hello" },
} as TranscriptMenuTarget;

function menu(options: { rewindLocked?: boolean; readOnly?: boolean } = {}) {
  const handlers = options.readOnly
    ? {}
    : {
        onNavigateToEntry: () => undefined,
        onEditEntry: () => undefined,
        onForkFromEntry: () => undefined,
      };
  return transcriptMenuModel(target, undefined, {
    treeEntriesById: new Map([["e1", entry]]),
    copyText: () => undefined,
    quoteInComposer: () => undefined,
    onOpenHistory: () => undefined,
    rewindLocked: options.rewindLocked,
    ...handlers,
  });
}

function item(items: ContextMenuItem[], label: string) {
  return items.find(
    (candidate) =>
      (candidate.type === undefined || candidate.type === "item") &&
      candidate.label === label,
  ) as { disabled?: boolean } | undefined;
}

test("offers rewind and edit when the conversation is idle", () => {
  const items = menu();
  assert.equal(item(items, "Rewind to here")?.disabled, undefined);
  assert.equal(item(items, "Fork from here")?.disabled, undefined);
  assert.equal(item(items, "Edit message")?.disabled, undefined);
  assert.ok(item(items, "History"));
});

test("disables rewind and edit while work is running", () => {
  const items = menu({ rewindLocked: true });
  assert.equal(item(items, "Rewind to here")?.disabled, true);
  assert.equal(item(items, "Fork from here")?.disabled, true);
  assert.equal(item(items, "Edit message")?.disabled, true);
});

test("omits rewind and edit for read-only history but keeps History", () => {
  const items = menu({ readOnly: true });
  assert.equal(item(items, "Rewind to here"), undefined);
  assert.equal(item(items, "Fork from here"), undefined);
  assert.equal(item(items, "Edit message"), undefined);
  assert.ok(item(items, "History"));
});

describe("read aloud", () => {
  const assistantTarget = {
    kind: "message",
    item: { id: "a1", role: "assistant", text: "Use `fooBar`." },
  } as TranscriptMenuTarget;

  function readAloudMenu(
    options: {
      ready?: boolean;
      reading?: string;
      off?: boolean;
      target?: TranscriptMenuTarget;
      selection?: TranscriptSelection;
    } = {},
  ) {
    const calls: string[] = [];
    const read: Array<{ content: unknown; messageId: string }> = [];
    const items = transcriptMenuModel(
      options.target ?? assistantTarget,
      options.selection,
      {
        treeEntriesById: new Map(),
        copyText: () => undefined,
        quoteInComposer: () => undefined,
        readAloud: options.off
          ? undefined
          : {
              ready: options.ready ?? true,
              isReading: (id) => id === options.reading,
              read: (content, messageId) => read.push({ content, messageId }),
              stop: () => calls.push("stop"),
              openSettings: () => calls.push("settings"),
            },
      },
    );
    return { items, calls, read };
  }

  function select(items: ContextMenuItem[], label: string) {
    const found = items.find(
      (candidate) =>
        (candidate.type === undefined || candidate.type === "item") &&
        candidate.label === label,
    ) as { onSelect?: () => void; disabled?: boolean } | undefined;
    found?.onSelect?.();
    return found;
  }

  test("is hidden while read aloud is off", () => {
    const { items } = readAloudMenu({ off: true });
    assert.equal(item(items, "Read aloud"), undefined);
    assert.equal(item(items, "Set up read aloud"), undefined);
  });

  test("is hidden for user messages and other targets", () => {
    assert.equal(
      item(readAloudMenu({ target }).items, "Read aloud"),
      undefined,
    );
    const thinking = {
      kind: "thinking",
      item: { id: "a1", role: "assistant", text: "hmm" },
    } as TranscriptMenuTarget;
    assert.equal(
      item(readAloudMenu({ target: thinking }).items, "Read aloud"),
      undefined,
    );
  });

  test("opens Read aloud settings until a model is installed", () => {
    const { items, calls } = readAloudMenu({ ready: false });
    assert.equal(item(items, "Read aloud"), undefined);
    assert.ok(select(items, "Set up read aloud"));
    assert.deepEqual(calls, ["settings"]);
  });

  test("reads the whole message as Markdown", () => {
    const { items, read } = readAloudMenu();
    select(items, "Read aloud");
    assert.deepEqual(read, [
      {
        content: { text: "Use `fooBar`.", markdown: "Use `fooBar`." },
        messageId: "a1",
      },
    ]);
  });

  test("reads the selection when there is one", () => {
    const selection = { text: "foo bar", markdown: "`fooBar`" };
    const { items, read } = readAloudMenu({ selection });
    select(items, "Read aloud");
    assert.deepEqual(read, [{ content: selection, messageId: "a1" }]);
  });

  test("offers Stop reading while this message plays", () => {
    const { items, calls } = readAloudMenu({ reading: "a1" });
    assert.equal(item(items, "Read aloud"), undefined);
    select(items, "Stop reading");
    assert.deepEqual(calls, ["stop"]);
    // Another message playing still offers Read aloud here.
    assert.ok(item(readAloudMenu({ reading: "other" }).items, "Read aloud"));
  });

  test("a message still streaming cannot be read yet", () => {
    const live = {
      kind: "message",
      item: { liveMessageId: "live-1", role: "assistant", text: "Hi" },
    } as TranscriptMenuTarget;
    const { items } = readAloudMenu({ target: live });
    assert.equal(item(items, "Read aloud")?.disabled, true);
  });
});
