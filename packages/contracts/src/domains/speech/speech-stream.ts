/**
 * Wire format of the `POST /api/speech/synthesize` response body
 * (`application/vnd.nerve.speech-stream`): a sequence of frames, each
 * `[type: u8][length: u32 little-endian][payload: length bytes]`.
 *
 * - `header` (once, first): JSON {@link SpeechStreamHeader}.
 * - `mark` (optional, before a `pcm` frame): the `[start, end)` character range of
 *   the request text that the next `pcm` frame speaks, as two u32 little-endian
 *   offsets (UTF-16 code units).
 * - `pcm` (one per sentence): mono signed 16-bit little-endian samples.
 * - `error` (at most once, then the body ends): JSON {@link SpeechStreamError}.
 * - `end` (once, last on success): empty payload.
 *
 * Errors before the first frame are ordinary HTTP error responses.
 */

export const SPEECH_STREAM_CONTENT_TYPE = "application/vnd.nerve.speech-stream";

export const SpeechFrameType = {
  header: 1,
  pcm: 2,
  error: 3,
  end: 4,
  mark: 5,
} as const;
export type SpeechFrameType =
  (typeof SpeechFrameType)[keyof typeof SpeechFrameType];

/** Largest payload a decoder accepts (one sentence of PCM is far smaller). */
export const SPEECH_FRAME_MAX_BYTES = 16 * 1024 * 1024;

const FRAME_HEADER_BYTES = 5;

export type SpeechStreamHeader = {
  sampleRate: number;
  channels: 1;
  format: "s16le";
};

export type SpeechStreamError = { code: string; message: string };

export type SpeechFrame =
  | { type: "header"; header: SpeechStreamHeader }
  | { type: "mark"; start: number; end: number }
  | { type: "pcm"; samples: Int16Array }
  | { type: "error"; error: SpeechStreamError }
  | { type: "end" };

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder();

export function encodeSpeechFrame(
  type: SpeechFrameType,
  payload: Uint8Array = new Uint8Array(0),
): Uint8Array {
  const frame = new Uint8Array(FRAME_HEADER_BYTES + payload.byteLength);
  const view = new DataView(frame.buffer);
  view.setUint8(0, type);
  view.setUint32(1, payload.byteLength, true);
  frame.set(payload, FRAME_HEADER_BYTES);
  return frame;
}

export function encodeSpeechHeaderFrame(
  header: SpeechStreamHeader,
): Uint8Array {
  return encodeSpeechFrame(
    SpeechFrameType.header,
    textEncoder.encode(JSON.stringify(header)),
  );
}

export function encodeSpeechPcmFrame(samples: Int16Array): Uint8Array {
  const bytes = new Uint8Array(samples.length * 2);
  const view = new DataView(bytes.buffer);
  for (let i = 0; i < samples.length; i += 1) {
    view.setInt16(i * 2, samples[i], true);
  }
  return encodeSpeechFrame(SpeechFrameType.pcm, bytes);
}

/** Says which part of the request text the next `pcm` frame speaks. */
export function encodeSpeechMarkFrame(start: number, end: number): Uint8Array {
  const payload = new Uint8Array(8);
  const view = new DataView(payload.buffer);
  view.setUint32(0, start, true);
  view.setUint32(4, end, true);
  return encodeSpeechFrame(SpeechFrameType.mark, payload);
}

export function encodeSpeechErrorFrame(error: SpeechStreamError): Uint8Array {
  return encodeSpeechFrame(
    SpeechFrameType.error,
    textEncoder.encode(JSON.stringify(error)),
  );
}

export function encodeSpeechEndFrame(): Uint8Array {
  return encodeSpeechFrame(SpeechFrameType.end);
}

/** Incremental decoder: feed body chunks as they arrive, get whole frames back. */
export class SpeechFrameDecoder {
  #buffer: Uint8Array = new Uint8Array(0);

  push(chunk: Uint8Array): SpeechFrame[] {
    this.#buffer = concat(this.#buffer, chunk);
    const frames: SpeechFrame[] = [];
    let offset = 0;
    while (this.#buffer.byteLength - offset >= FRAME_HEADER_BYTES) {
      const view = new DataView(
        this.#buffer.buffer,
        this.#buffer.byteOffset + offset,
      );
      const type = view.getUint8(0);
      const length = view.getUint32(1, true);
      if (length > SPEECH_FRAME_MAX_BYTES) {
        throw new Error(`Speech frame too large: ${length} bytes.`);
      }
      const start = offset + FRAME_HEADER_BYTES;
      if (this.#buffer.byteLength - start < length) break;
      frames.push(
        decodePayload(type, this.#buffer.subarray(start, start + length)),
      );
      offset = start + length;
    }
    this.#buffer = this.#buffer.slice(offset);
    return frames;
  }

  /** True when bytes of an incomplete frame remain. */
  get hasPartialFrame(): boolean {
    return this.#buffer.byteLength > 0;
  }
}

function decodePayload(type: number, payload: Uint8Array): SpeechFrame {
  switch (type) {
    case SpeechFrameType.header:
      return {
        type: "header",
        header: JSON.parse(textDecoder.decode(payload)) as SpeechStreamHeader,
      };
    case SpeechFrameType.mark: {
      if (payload.byteLength !== 8) {
        throw new Error("Speech mark frame must be 8 bytes.");
      }
      const view = new DataView(
        payload.buffer,
        payload.byteOffset,
        payload.byteLength,
      );
      return {
        type: "mark",
        start: view.getUint32(0, true),
        end: view.getUint32(4, true),
      };
    }
    case SpeechFrameType.pcm: {
      if (payload.byteLength % 2 !== 0) {
        throw new Error("Speech PCM frame has an odd byte length.");
      }
      const view = new DataView(
        payload.buffer,
        payload.byteOffset,
        payload.byteLength,
      );
      const samples = new Int16Array(payload.byteLength / 2);
      for (let i = 0; i < samples.length; i += 1) {
        samples[i] = view.getInt16(i * 2, true);
      }
      return { type: "pcm", samples };
    }
    case SpeechFrameType.error:
      return {
        type: "error",
        error: JSON.parse(textDecoder.decode(payload)) as SpeechStreamError,
      };
    case SpeechFrameType.end:
      return { type: "end" };
    default:
      throw new Error(`Unknown speech frame type ${type}.`);
  }
}

function concat(a: Uint8Array, b: Uint8Array): Uint8Array {
  if (a.byteLength === 0) return b.slice();
  const out = new Uint8Array(a.byteLength + b.byteLength);
  out.set(a, 0);
  out.set(b, a.byteLength);
  return out;
}
