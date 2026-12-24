import assert from "node:assert/strict";
import { test } from "node:test";
import { openCoreDatabase } from "./database.js";
import { ConversationEventRepository } from "./conversation-event.repository.js";

test("the tree has every branch with its messages, without thinking or cache refreshes", () => {
  const db = openCoreDatabase(":memory:");
  try {
    db.sqlite
      .exec(`CREATE TABLE conversation_event (id TEXT PRIMARY KEY, conversation_id TEXT,
      sequence INTEGER, previous_event_id TEXT, event_type TEXT, payload TEXT, created_at TEXT)`);
    const insert = db.sqlite.prepare(
      "INSERT INTO conversation_event VALUES (?, ?, ?, ?, ?, ?, ?)",
    );
    const at = "2026-10-10T00:00:00.000Z";
    const add = (
      sequence: number,
      id: string,
      previous: string | null,
      type: string,
      payload: object,
      conversation = "c",
    ) =>
      insert.run(
        id,
        conversation,
        sequence,
        previous,
        type,
        JSON.stringify(payload),
        at,
      );
    add(1, "ask", null, "user_message", {
      text: "expanded",
      originalText: "Two\nlines",
    });
    add(2, "reply", "ask", "assistant_message", {
      content: [
        { type: "thinking", thinking: "secret" },
        { type: "text", text: "First" },
        { type: "toolCall", id: "t", name: "bash", arguments: {} },
        { type: "text", text: "Second" },
      ],
    });
    add(3, "warm", "reply", "system_event", { subtype: "cache_warm" });
    add(4, "next", "warm", "user_message", { originalText: "On" });
    add(5, "other", "reply", "user_message", { originalText: "Other" });
    add(6, "elsewhere", null, "user_message", { originalText: "No" }, "d");

    const node = (
      id: string,
      previousEventId: string | null,
      type: string,
      text: string,
      toolCalls = 0,
    ) => ({ id, previousEventId, type, text, toolCalls, createdAt: at });
    assert.deepEqual(new ConversationEventRepository(db).treeNodes("c"), [
      node("ask", null, "user_message", "Two\nlines"),
      node("reply", "ask", "assistant_message", "First\n\nSecond", 1),
      node("next", "reply", "user_message", "On"),
      node("other", "reply", "user_message", "Other"),
    ]);
  } finally {
    db.close();
  }
});
