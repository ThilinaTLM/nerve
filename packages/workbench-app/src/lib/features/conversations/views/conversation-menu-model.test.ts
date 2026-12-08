import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { ContextMenuItem } from "@nervekit/ui-kit/components/composites/context-menu-list";
import type {
  TranscriptMenuTarget,
  TranscriptSelection,
} from "$lib/presentation/conversations";
import type { ConversationEntry } from "$lib/presentation/view-models/conversation";
import type { TranscriptItem } from "$lib/presentation/state/transcript-types";
import {
  messageActionsModel,
  readAloudOffered,
  transcriptMenuModel,
  type MessageReadingState,
  type ReadAloudMenuHandlers,
} from "./conversation-menu-model";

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
              stateOf: (id): MessageReadingState => ({
                status: id === options.reading ? "reading" : "idle",
              }),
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

  test("is hidden where read aloud is not offered", () => {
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

void test("read aloud is offered on the phone only once it is on", () => {
  assert.equal(readAloudOffered(true, true), true);
  assert.equal(readAloudOffered(false, true), false);
  // Desktop offers it to set it up.
  assert.equal(readAloudOffered(false, false), true);
});

void describe("message actions", () => {
  const reply: TranscriptItem = {
    id: "a1",
    role: "assistant",
    text: "Use `fooBar`.",
  };

  function actions(
    options: {
      ready?: boolean;
      state?: MessageReadingState;
      off?: boolean;
    } = {},
  ) {
    const calls: unknown[] = [];
    const readAloud: ReadAloudMenuHandlers = {
      ready: options.ready ?? true,
      stateOf: () => options.state ?? { status: "idle" },
      read: (content, messageId) => calls.push(["read", content, messageId]),
      stop: () => calls.push("stop"),
      openSettings: () => calls.push("settings"),
    };
    const model = messageActionsModel({
      copyText: (text) => {
        calls.push(["copy", text]);
        return Promise.resolve(true);
      },
      quoteInComposer: (text) => calls.push(["quote", text]),
      readAloud: () => (options.off ? undefined : readAloud),
    });
    return { model, calls };
  }

  void test("copy and quote take the whole message Markdown", async () => {
    const { model, calls } = actions();
    assert.equal(await model.copy(reply), true);
    model.quote(reply);
    assert.deepEqual(calls, [
      ["copy", "Use `fooBar`."],
      ["quote", "Use `fooBar`."],
    ]);
  });

  void test("the speaker is hidden where read aloud is not offered", () => {
    assert.equal(actions({ off: true }).model.readAloud(reply), undefined);
    const user: TranscriptItem = { id: "u1", role: "user", text: "Hi" };
    assert.equal(actions().model.readAloud(user), undefined);
  });

  void test("the speaker opens settings until read aloud is on", () => {
    const { model, calls } = actions({ ready: false });
    const speaker = model.readAloud(reply);
    assert.equal(speaker?.status, "setup");
    speaker?.activate();
    assert.deepEqual(calls, ["settings"]);
  });

  void test("the speaker follows the reading of its message", () => {
    const idle = actions();
    idle.model.readAloud(reply)?.activate();
    assert.deepEqual(idle.calls, [
      ["read", { text: "Use `fooBar`.", markdown: "Use `fooBar`." }, "a1"],
    ]);

    const preparing = actions({ state: { status: "preparing" } });
    assert.equal(preparing.model.readAloud(reply)?.status, "preparing");

    const reading = actions({ state: { status: "reading" } });
    reading.model.readAloud(reply)?.activate();
    assert.deepEqual(reading.calls, ["stop"]);

    const failed = actions({ state: { status: "failed", error: "No model." } });
    const speaker = failed.model.readAloud(reply);
    assert.equal(speaker?.error, "No model.");
    speaker?.activate();
    assert.deepEqual(failed.calls, ["settings"]);
  });

  void test("an unsaved reply cannot be read yet", () => {
    const live: TranscriptItem = {
      liveMessageId: "live-1",
      role: "assistant",
      text: "Hi",
    };
    assert.equal(actions().model.readAloud(live)?.disabled, true);
  });
});

describe("tool menus", () => {
  const call = (id: string, toolName: string) =>
    ({
      id,
      toolName,
      status: "completed",
      argsPreview: { path: `${id}.ts` },
      resultPreview: "ok",
    }) as unknown as Extract<
      TranscriptMenuTarget,
      { kind: "tool" }
    >["toolCall"];
  const build = (menuTarget: TranscriptMenuTarget) => {
    const copied: string[] = [];
    const items = transcriptMenuModel(menuTarget, undefined, {
      treeEntriesById: new Map(),
      copyText: (text) => void copied.push(text),
      quoteInComposer: () => undefined,
      onNavigateToEntry: () => undefined,
      onForkFromEntry: () => undefined,
      onOpenHistory: () => undefined,
    });
    return { items, copied };
  };
  const select = (items: ContextMenuItem[], label: string) =>
    (
      items.find(
        (candidate) =>
          (candidate.type === undefined || candidate.type === "item") &&
          candidate.label === label,
      ) as { onSelect: () => void } | undefined
    )?.onSelect();

  test("a tool group copies every call, toggles, and rewinds to its last call", () => {
    let toggled = false;
    const { items, copied } = build({
      kind: "tool_group",
      calls: [call("a", "read"), call("b", "bash")],
      anchorEntryId: "e9",
      open: false,
      onToggle: () => (toggled = true),
    });
    select(items, "Copy content");
    assert.match(copied[0] ?? "", /^read\n[\s\S]*\n\nbash\n/);
    select(items, "Expand group");
    assert.equal(toggled, true);
    assert.equal(item(items, "Rewind to here")?.disabled, undefined);
    assert.equal(item(items, "Copy ID"), undefined);
  });

  test("a drafting call keeps a menu with nothing settled to act on", () => {
    const { items } = build({ kind: "tool_draft", toolName: "bash" });
    assert.equal(item(items, "Copy selection")?.disabled, true);
    assert.equal(item(items, "Copy content")?.disabled, true);
    assert.equal(item(items, "Rewind to here"), undefined);
    assert.ok(item(items, "History"));
  });
});
