/**
 * Framing of the sidecar protocol (protocol/schema.json):
 * `u32be jsonLength`, `u32be attachmentLength`, JSON (UTF-8), attachment bytes.
 *
 * Large strings and binary data travel as attachments so that they never pass
 * through the JSON parser. The frame's `att` list says where each one belongs;
 * the JSON holds `null` at that place, so key order survives.
 */

export const MAX_FRAME_BYTES = 512 * 1024 * 1024;
const HEADER_BYTES = 8;

export type Attachment = {
  /** Keys and indices from the frame root to the value. */
  at: (string | number)[];
  len: number;
  /** Binary data; absent: UTF-8 text that becomes a string again. */
  raw?: true;
};

/**
 * Encodes one frame. The `data` string of every `{ type: "image" }` block and
 * every `Uint8Array` value become attachments.
 */
export function encodeFrame(frame: object): Buffer {
  const att: Attachment[] = [];
  const parts: Buffer[] = [];
  const path: (string | number)[] = [];
  const detach = (bytes: Buffer, raw: boolean): null => {
    att.push({
      at: [...path],
      len: bytes.length,
      ...(raw ? { raw: true } : {}),
    });
    parts.push(bytes);
    return null;
  };
  const walk = (value: unknown): unknown => {
    if (value instanceof Uint8Array)
      return detach(
        Buffer.from(value.buffer, value.byteOffset, value.byteLength),
        true,
      );
    if (value === null || typeof value !== "object") return value;
    const isArray = Array.isArray(value);
    let copy: Record<string | number, unknown> | undefined;
    const record = value as Record<string | number, unknown>;
    const image = !isArray && record.type === "image";
    for (const key of isArray ? value.keys() : Object.keys(record)) {
      const child = record[key];
      path.push(key);
      const next =
        image && key === "data" && typeof child === "string"
          ? detach(Buffer.from(child, "utf8"), false)
          : walk(child);
      path.pop();
      if (next !== child) {
        copy ??= (isArray ? [...value] : { ...record }) as typeof record;
        copy[key] = next;
      }
    }
    return copy ?? value;
  };
  const body = walk(frame) as Record<string, unknown>;
  const json = Buffer.from(
    JSON.stringify(att.length > 0 ? { ...body, att } : body),
    "utf8",
  );
  const attachmentLength = parts.reduce((sum, part) => sum + part.length, 0);
  if (json.length + attachmentLength > MAX_FRAME_BYTES)
    throw new Error("Frame exceeds the size limit.");
  const header = Buffer.alloc(HEADER_BYTES);
  header.writeUInt32BE(json.length, 0);
  header.writeUInt32BE(attachmentLength, 4);
  return Buffer.concat([header, json, ...parts]);
}

function decodeFrame(json: Buffer, attachments: Buffer): unknown {
  const frame = JSON.parse(json.toString("utf8")) as Record<string, unknown>;
  const att = (frame.att ?? []) as Attachment[];
  delete frame.att;
  let offset = 0;
  for (const { at, len, raw } of att) {
    if (offset + len > attachments.length)
      throw new Error("Attachment lengths exceed the frame.");
    const bytes = attachments.subarray(offset, offset + len);
    offset += len;
    let target = frame as Record<string | number, unknown>;
    for (const key of at.slice(0, -1))
      target = target[key] as Record<string | number, unknown>;
    target[at[at.length - 1]] = raw ? Buffer.from(bytes) : bytes.toString();
  }
  if (offset !== attachments.length)
    throw new Error("Attachment lengths do not match the frame.");
  return frame;
}

/** Splits a byte stream into frames. Throws on a malformed or oversized frame. */
export class FrameDecoder {
  #chunks: Buffer[] = [];
  #buffered = 0;
  #lengths?: { json: number; attachments: number };

  push(chunk: Buffer): unknown[] {
    this.#chunks.push(chunk);
    this.#buffered += chunk.length;
    const frames: unknown[] = [];
    for (;;) {
      if (!this.#lengths) {
        if (this.#buffered < HEADER_BYTES) break;
        const header = this.#take(HEADER_BYTES);
        this.#lengths = {
          json: header.readUInt32BE(0),
          attachments: header.readUInt32BE(4),
        };
        if (this.#lengths.json + this.#lengths.attachments > MAX_FRAME_BYTES)
          throw new Error("Frame exceeds the size limit.");
      }
      const { json, attachments } = this.#lengths;
      if (this.#buffered < json + attachments) break;
      this.#lengths = undefined;
      frames.push(decodeFrame(this.#take(json), this.#take(attachments)));
    }
    return frames;
  }

  /** Joins chunks only when a whole part has arrived. */
  #take(length: number): Buffer {
    if ((this.#chunks[0]?.length ?? 0) < length)
      this.#chunks = [Buffer.concat(this.#chunks)];
    const [first = Buffer.alloc(0)] = this.#chunks;
    this.#chunks[0] = first.subarray(length);
    this.#buffered -= length;
    return first.subarray(0, length);
  }
}
