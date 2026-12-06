import { ApplicationError } from "../../core/application-error.js";

export const DICTATION_SAMPLE_RATE = 16_000;

function invalid(message: string): ApplicationError {
  return new ApplicationError(400, "UNSUPPORTED_AUDIO_FORMAT", message);
}

/**
 * Reads the samples of a 16 kHz mono PCM16 WAV file, the format the clients
 * record. Other layouts are rejected rather than resampled: the local model
 * would transcribe them wrongly.
 */
export function parseWavPcm16Mono16k(data: Uint8Array): Int16Array {
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const tag = (offset: number) =>
    offset + 4 <= data.byteLength
      ? String.fromCharCode(...data.subarray(offset, offset + 4))
      : "";
  if (tag(0) !== "RIFF" || tag(8) !== "WAVE") {
    throw invalid("Local dictation needs a WAV recording.");
  }
  let formatSeen = false;
  let offset = 12;
  while (offset + 8 <= data.byteLength) {
    const id = tag(offset);
    const declared = view.getUint32(offset + 4, true);
    const start = offset + 8;
    if (id === "fmt ") {
      if (declared < 16 || start + 16 > data.byteLength) {
        throw invalid("The WAV header is damaged.");
      }
      const format = view.getUint16(start, true);
      const channels = view.getUint16(start + 2, true);
      const sampleRate = view.getUint32(start + 4, true);
      const bits = view.getUint16(start + 14, true);
      // 0xFFFE is WAVE_FORMAT_EXTENSIBLE, which browsers do not write for PCM16 mono.
      if (
        format !== 1 ||
        channels !== 1 ||
        sampleRate !== DICTATION_SAMPLE_RATE ||
        bits !== 16
      ) {
        throw invalid("Local dictation needs 16 kHz mono 16-bit WAV audio.");
      }
      formatSeen = true;
    } else if (id === "data") {
      if (!formatSeen) throw invalid("The WAV header is damaged.");
      // A streamed recording may declare 0 or 0xFFFFFFFF: take what is there.
      const available = data.byteLength - start;
      const bytes =
        declared === 0 || declared > available ? available : declared;
      const count = Math.floor(bytes / 2);
      const samples = new Int16Array(count);
      for (let index = 0; index < count; index += 1) {
        samples[index] = view.getInt16(start + index * 2, true);
      }
      return samples;
    }
    offset = start + declared + (declared % 2);
  }
  throw invalid("The WAV file has no audio data.");
}

/**
 * Exact duration of a WAV clip from its header (`byteRate`) and data size, or
 * undefined when the bytes are not a readable WAV. Not limited to 16 kHz mono.
 */
export function wavDurationMs(data: Uint8Array): number | undefined {
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const tag = (offset: number) =>
    offset + 4 <= data.byteLength
      ? String.fromCharCode(...data.subarray(offset, offset + 4))
      : "";
  if (tag(0) !== "RIFF" || tag(8) !== "WAVE") return undefined;
  let byteRate = 0;
  let offset = 12;
  while (offset + 8 <= data.byteLength) {
    const id = tag(offset);
    const declared = view.getUint32(offset + 4, true);
    const start = offset + 8;
    if (id === "fmt " && start + 16 <= data.byteLength) {
      byteRate = view.getUint32(start + 8, true);
    } else if (id === "data") {
      if (byteRate === 0) return undefined;
      const available = data.byteLength - start;
      const bytes =
        declared === 0 || declared > available ? available : declared;
      return (bytes * 1000) / byteRate;
    }
    offset = start + declared + (declared % 2);
  }
  return undefined;
}
