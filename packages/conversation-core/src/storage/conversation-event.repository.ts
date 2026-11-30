import type { SQLOutputValue } from "node:sqlite";
import {
  conversationEventSchema,
  transferConversationEvent,
  type TransferredConversationEvent,
  type ConversationEvent,
  type ConversationAgentUsage,
  type ConversationUsageSummary,
  type EventTreeNode,
} from "@nervekit/contracts/core";
import type { CoreDatabase } from "./database.js";

type AppendEvent<T> = T extends ConversationEvent
  ? Omit<T, "sequence" | "previousEventId"> & {
      previousEventId?: string | null;
    }
  : never;
export type AppendConversationEvent = AppendEvent<ConversationEvent>;
export interface HistoryPage {
  headEventId?: string | null;
  beforeEventId?: string;
  limit: number;
}

export class ConversationEventRepository {
  constructor(
    private readonly db: CoreDatabase,
    private readonly onFailure?: (id: string, error: unknown) => void,
  ) {}
  private readonly mapEvent = (
    row: Record<string, SQLOutputValue>,
  ): ConversationEvent => this.guarded(row, mapEvent);
  // Rows are written by this repository after schema validation; client-bound
  // reads skip re-validating them (zod costs ~30x the structural mapping).
  private readonly mapTrustedEvent = (
    row: Record<string, SQLOutputValue>,
  ): ConversationEvent => this.guarded(row, mapTrustedEvent);
  private guarded(
    row: Record<string, SQLOutputValue>,
    map: (row: Record<string, SQLOutputValue>) => ConversationEvent,
  ): ConversationEvent {
    try {
      return map(row);
    } catch (error) {
      this.onFailure?.(String(row.conversation_id), error);
      throw error;
    }
  }

  getUsage(conversationId: string): ConversationAgentUsage {
    const rows = this.db.sqlite
      .prepare(`WITH RECURSIVE agents(id) AS (
      SELECT id FROM conversation WHERE id = ?
      UNION SELECT c.id FROM conversation c JOIN agents a ON c.parent_conversation_id = a.id
    ) SELECT a.id = ? AS is_own, COUNT(DISTINCT a.id) AS agent_count,
      COALESCE(SUM(e.event_type = 'assistant_message'), 0) AS responseCount,
      COALESCE(SUM(e.event_type = 'system_event'), 0) AS cacheWarmCount,
      COALESCE(SUM(CASE WHEN e.event_type = 'system_event'
        THEN json_extract(e.payload, '$.usage.cost.total') END), 0) AS cacheWarmCost,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.input') END), 0) AS input,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.output') END), 0) AS output,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.cacheRead') END), 0) AS cacheRead,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.cacheWrite') END), 0) AS cacheWrite,
      COALESCE(SUM(json_extract(e.payload, '$.usage.cost.total')), 0) AS cost
      FROM agents a LEFT JOIN conversation_event e ON e.conversation_id = a.id
        AND (e.event_type = 'assistant_message' OR (e.event_type = 'system_event'
          AND json_extract(e.payload, '$.subtype') = 'cache_warm'))
      GROUP BY is_own`)
      .all(conversationId, conversationId);
    if (!rows.length)
      throw new Error(`Conversation not found: ${conversationId}`);
    const summary = (isOwn: boolean): ConversationUsageSummary => {
      const row = rows.find((row) => Boolean(row.is_own) === isOwn);
      const input = Number(row?.input ?? 0);
      const output = Number(row?.output ?? 0);
      const cacheRead = Number(row?.cacheRead ?? 0);
      const cacheWrite = Number(row?.cacheWrite ?? 0);
      return {
        responseCount: Number(row?.responseCount ?? 0),
        input,
        output,
        cacheRead,
        cacheWrite,
        totalTokens: input + cacheRead + cacheWrite + output,
        cost: Number(row?.cost ?? 0),
        cacheWarmCount: Number(row?.cacheWarmCount ?? 0),
        cacheWarmCost: Number(row?.cacheWarmCost ?? 0),
      };
    };
    const own = summary(true);
    const subagents = summary(false);
    const total = { ...own };
    for (const key of Object.keys(total) as (keyof ConversationUsageSummary)[])
      total[key] += subagents[key];
    return {
      own,
      subagents,
      total,
      subagentCount: Number(rows.find((row) => !row.is_own)?.agent_count ?? 0),
    };
  }

  /** Validate without retaining an entire conversation's history in memory. */
  validate(conversationId: string): void {
    for (const row of this.db.sqlite
      .prepare(
        "SELECT * FROM conversation_event WHERE conversation_id = ? ORDER BY sequence",
      )
      .iterate(conversationId))
      this.mapEvent(row);
  }

  get(id: string): ConversationEvent | null {
    const row = this.db.sqlite
      .prepare("SELECT * FROM conversation_event WHERE id = ?")
      .get(id);
    return row ? this.mapEvent(row) : null;
  }

  latestExecution(conversationId: string): ConversationEvent | undefined {
    const row = this.db.sqlite
      .prepare(`SELECT * FROM conversation_event
        WHERE conversation_id = ? AND event_type = 'system_event'
          AND json_extract(payload, '$.subtype') = 'execution_state'
        ORDER BY sequence DESC LIMIT 1`)
      .get(conversationId);
    return row ? this.mapEvent(row) : undefined;
  }

  lastSequence(conversationId: string): number {
    const row = this.db.sqlite
      .prepare(
        "SELECT COALESCE(MAX(sequence), 0) AS sequence FROM conversation_event WHERE conversation_id = ?",
      )
      .get(conversationId)!;
    return Number(row.sequence);
  }

  /** Settled-call lookup without loading every conversation's history. */
  findToolCallResponse(toolCallId: string): ConversationEvent | null {
    const row = this.db.sqlite
      .prepare(`SELECT * FROM conversation_event
        WHERE event_type = 'tool_call_response'
          AND json_extract(payload, '$.toolCallId') = ?
        LIMIT 1`)
      .get(toolCallId);
    return row ? this.mapEvent(row) : null;
  }

  findByInputId(inputId: string): ConversationEvent | null {
    const row = this.db.sqlite
      .prepare("SELECT * FROM conversation_event WHERE input_id = ?")
      .get(inputId);
    return row ? this.mapEvent(row) : null;
  }

  append(input: AppendConversationEvent): ConversationEvent {
    return this.db.transaction(() => {
      const conversation = this.db.sqlite
        .prepare("SELECT head_event_id FROM conversation WHERE id = ?")
        .get(input.conversationId);
      if (!conversation)
        throw new Error(`Conversation not found: ${input.conversationId}`);
      const allocation = this.db.sqlite
        .prepare(
          "SELECT COALESCE(MAX(sequence), 0) + 1 AS sequence FROM conversation_event WHERE conversation_id = ?",
        )
        .get(input.conversationId)!;
      const event = conversationEventSchema.parse({
        ...input,
        sequence: allocation.sequence,
        previousEventId:
          input.previousEventId === undefined
            ? conversation.head_event_id
            : input.previousEventId,
      });
      this.insert(event);
      // Cache refreshes are bookkeeping, not activity: they must not reorder conversation lists.
      const touches = !(
        event.type === "system_event" && event.payload.subtype === "cache_warm"
      );
      this.db.sqlite
        .prepare(`UPDATE conversation SET head_event_id = ?, updated_at = COALESCE(?, updated_at),
        last_user_message_at = CASE WHEN ? = 'user_message' THEN ? ELSE last_user_message_at END WHERE id = ?`)
        .run(
          event.id,
          touches ? event.createdAt : null,
          event.type,
          event.createdAt,
          event.conversationId,
        );
      return event;
    });
  }

  // Importers can preserve append sequences without changing the selected head.
  insert(input: ConversationEvent): ConversationEvent {
    const event = conversationEventSchema.parse(input);
    if (event.previousEventId !== null) {
      const previous = this.get(event.previousEventId);
      if (
        !previous ||
        previous.conversationId !== event.conversationId ||
        previous.sequence >= event.sequence
      ) {
        throw new Error(
          "Event predecessor must be an earlier event in the same conversation",
        );
      }
    }
    this.db.sqlite
      .prepare(`INSERT INTO conversation_event
      (id, conversation_id, sequence, previous_event_id, event_type, llm_representation, turn_id, input_id, payload, created_at)
      VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`)
      .run(
        event.id,
        event.conversationId,
        event.sequence,
        event.previousEventId,
        event.type,
        event.llmRepresentation,
        event.turnId,
        event.inputId,
        JSON.stringify(event.payload),
        event.createdAt,
      );
    return event;
  }

  // Newest first; beforeEventId is exclusive and must occur on the selected path.
  pathFromHead(conversationId: string, page: HistoryPage): ConversationEvent[] {
    return Array.from(
      this.pathRowsFromHead(conversationId, page),
      this.mapEvent,
    );
  }

  private pathRowsFromHead(
    conversationId: string,
    page: HistoryPage,
  ): Iterable<Record<string, SQLOutputValue>> {
    if (!Number.isSafeInteger(page.limit) || page.limit <= 0)
      throw new Error("History limit must be a positive integer");
    const conversation = this.db.sqlite
      .prepare("SELECT head_event_id FROM conversation WHERE id = ?")
      .get(conversationId);
    if (!conversation)
      throw new Error(`Conversation not found: ${conversationId}`);
    const headEventId =
      page.headEventId === undefined
        ? conversation.head_event_id
        : page.headEventId;
    if (headEventId === null) return [];
    const head = this.get(String(headEventId));
    if (!head || head.conversationId !== conversationId)
      throw new Error("History head must belong to the conversation");
    return (
      this.db.sqlite
        // Walk the path over narrow columns; payloads are read only for the page.
        .prepare(`WITH RECURSIVE path(id, previous_event_id, sequence) AS (
      SELECT id, previous_event_id, sequence FROM conversation_event WHERE conversation_id = ? AND id = ?
      UNION ALL SELECT e.id, e.previous_event_id, e.sequence FROM conversation_event e JOIN path p ON e.id = p.previous_event_id WHERE e.conversation_id = ?
    ), page AS (
      SELECT id FROM path WHERE (? IS NULL OR sequence < (SELECT sequence FROM path WHERE id = ?))
      ORDER BY sequence DESC LIMIT ?
    ) SELECT e.* FROM conversation_event e JOIN page ON e.id = page.id ORDER BY e.sequence DESC`)
        .iterate(
          conversationId,
          head.id,
          conversationId,
          page.beforeEventId ?? null,
          page.beforeEventId ?? null,
          page.limit,
        )
    );
  }

  /** Events from the root to `eventId` (inclusive), oldest first. */
  pathTo(conversationId: string, eventId: string): ConversationEvent[] {
    return this.pathFromHead(conversationId, {
      headEventId: eventId,
      limit: Number.MAX_SAFE_INTEGER,
    }).reverse();
  }

  since(conversationId: string, sequence: number): ConversationEvent[] {
    return this.db.sqlite
      .prepare(
        "SELECT * FROM conversation_event WHERE conversation_id = ? AND sequence > ? ORDER BY sequence",
      )
      .all(conversationId, sequence)
      .map(this.mapEvent);
  }

  historyPage(
    conversationId: string,
    page: HistoryPage,
  ): TransferredConversationEvent[] {
    return byteLimitedRows(
      this.pathRowsFromHead(conversationId, page),
      this.mapTrustedEvent,
    );
  }

  sincePage(
    conversationId: string,
    sequence: number,
  ): TransferredConversationEvent[] {
    const rows = this.db.sqlite
      .prepare(
        "SELECT * FROM conversation_event WHERE conversation_id = ? AND sequence > ? ORDER BY sequence LIMIT 100",
      )
      .iterate(conversationId, sequence);
    return byteLimitedRows(rows, this.mapTrustedEvent);
  }

  toolResponse(
    conversationId: string,
    toolCallId: string,
  ): Extract<ConversationEvent, { type: "tool_call_response" }> | null {
    const row = this.db.sqlite
      .prepare(
        "SELECT * FROM conversation_event WHERE conversation_id = ? AND event_type = 'tool_call_response' AND json_extract(payload, '$.toolCallId') = ? LIMIT 1",
      )
      .get(conversationId, toolCallId);
    const event = row ? this.mapEvent(row) : null;
    return event?.type === "tool_call_response" ? event : null;
  }

  /** Cache refreshes are left out; their successors link to the nearest kept ancestor. */
  treeNodes(conversationId: string): EventTreeNode[] {
    // Sequence order visits every predecessor before its successors.
    const hidden = new Map<string, string | null>();
    const nodes: EventTreeNode[] = [];
    for (const row of this.db.sqlite
      .prepare(
        "SELECT * FROM conversation_event WHERE conversation_id = ? ORDER BY sequence",
      )
      .iterate(conversationId)) {
      const event = this.mapEvent(row);
      const previous = event.previousEventId;
      const previousEventId =
        previous !== null && hidden.has(previous)
          ? hidden.get(previous)!
          : previous;
      if (
        event.type === "system_event" &&
        event.payload.subtype === "cache_warm"
      ) {
        hidden.set(event.id, previousEventId);
        continue;
      }
      nodes.push({
        id: event.id,
        previousEventId,
        type: event.type,
        preview: preview(event),
        createdAt: event.createdAt,
      });
    }
    return nodes;
  }
}

function mapEvent(row: Record<string, SQLOutputValue>): ConversationEvent {
  return conversationEventSchema.parse(rawEvent(row));
}

function mapTrustedEvent(
  row: Record<string, SQLOutputValue>,
): ConversationEvent {
  return rawEvent(row) as ConversationEvent;
}

function rawEvent(row: Record<string, SQLOutputValue>) {
  return {
    id: row.id,
    conversationId: row.conversation_id,
    sequence: row.sequence,
    previousEventId: row.previous_event_id,
    type: row.event_type,
    llmRepresentation: row.llm_representation,
    turnId: row.turn_id,
    inputId: row.input_id,
    payload: JSON.parse(String(row.payload)),
    createdAt: row.created_at,
  };
}

function preview(event: ConversationEvent): string {
  let text: string;
  switch (event.type) {
    case "user_message":
      text = event.payload.text;
      break;
    case "assistant_message":
      text = event.payload.content
        .map((block) =>
          block.type === "text"
            ? block.text
            : block.type === "thinking"
              ? block.thinking
              : block.name,
        )
        .join(" ");
      break;
    case "system_event":
      text =
        event.payload.subtype === "execution_state"
          ? event.payload.transition
          : event.payload.subtype === "cache_warm"
            ? "Prompt cache refreshed"
            : event.payload.text;
      break;
    case "tool_call_response":
      text = `${event.payload.toolName}: ${event.payload.outcome}`;
      break;
    case "compaction":
      text = event.payload.summary;
      break;
  }
  return text.replace(/\s+/g, " ").slice(0, 120);
}

/**
 * Page cap measured on raw stored payload bytes, which upper-bound the transferred
 * JSON (transfer only removes fields), so no event is re-serialized to size a page.
 * Stays under the 4 MB protocol message cap even for unstripped payloads.
 */
export const EVENT_PAGE_BYTES = 2.5 * 1024 * 1024;
// Fixed JSON envelope of an event excluding payload, with slack for long ids.
const EVENT_OVERHEAD_BYTES = 512;
/** Stops before the first row that would exceed maxBytes; the first row is always kept. */
export function byteLimitedRows(
  rows: Iterable<Record<string, SQLOutputValue>>,
  map: (row: Record<string, SQLOutputValue>) => ConversationEvent,
  maxBytes = EVENT_PAGE_BYTES,
): TransferredConversationEvent[] {
  const page: TransferredConversationEvent[] = [];
  let bytes = 2;
  for (const row of rows) {
    const size =
      Buffer.byteLength(String(row.payload)) +
      EVENT_OVERHEAD_BYTES +
      (page.length ? 1 : 0);
    if (page.length && bytes + size > maxBytes) break;
    page.push(transferConversationEvent(map(row)));
    bytes += size;
  }
  return page;
}
