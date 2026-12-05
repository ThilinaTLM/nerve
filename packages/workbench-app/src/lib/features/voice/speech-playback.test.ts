import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  encodeSpeechEndFrame,
  encodeSpeechErrorFrame,
  encodeSpeechHeaderFrame,
  encodeSpeechMarkFrame,
  encodeSpeechPcmFrame,
  type SpeechStreamHeader,
} from "@nervekit/contracts/speech";
import {
  PlaybackClock,
  PlaybackTimeline,
  SpeechStreamFailure,
  pcmToFloat32,
  readSpeechStream,
  segmentsInRange,
} from "./speech-playback";

const header: SpeechStreamHeader = {
  sampleRate: 24_000,
  channels: 1,
  format: "s16le",
};

function concat(parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, p) => sum + p.byteLength, 0));
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.byteLength;
  }
  return out;
}

/** A body delivered in `chunkSize`-byte pieces, so frames straddle chunks. */
function body(bytes: Uint8Array, chunkSize = 3): ReadableStream<Uint8Array> {
  let offset = 0;
  return new ReadableStream({
    pull(controller) {
      if (offset >= bytes.byteLength) {
        controller.close();
        return;
      }
      controller.enqueue(bytes.slice(offset, offset + chunkSize));
      offset += chunkSize;
    },
  });
}

async function read(bytes: Uint8Array) {
  const events: Array<string | number[]> = [];
  await readSpeechStream(body(bytes), {
    onHeader: (value) => events.push(`header ${value.sampleRate}`),
    onPcm: (samples) => events.push([...samples]),
  });
  return events;
}

describe("PlaybackClock", () => {
  it("schedules chunks back to back after a short lead", () => {
    const clock = new PlaybackClock(0.05);
    assert.equal(clock.schedule(1, 2), 1.05);
    // Arrives while the first still plays: starts when it ends.
    assert.equal(clock.schedule(1.5, 1), 3.05);
    assert.equal(clock.end, 4.05);
  });

  it("never schedules in the past after a gap", () => {
    const clock = new PlaybackClock(0.05);
    clock.schedule(0, 1);
    assert.equal(clock.schedule(10, 1), 10.05);
  });
});

describe("pcmToFloat32", () => {
  it("maps Int16 to [-1, 1)", () => {
    assert.deepEqual(
      [...pcmToFloat32(Int16Array.from([0, 16_384, -32_768, 32_767]))],
      [0, 0.5, -1, 32_767 / 32_768],
    );
  });
});

describe("readSpeechStream", () => {
  it("delivers the header and each sentence as it arrives", async () => {
    const events = await read(
      concat([
        encodeSpeechHeaderFrame(header),
        encodeSpeechPcmFrame(Int16Array.from([1, 2, 3])),
        encodeSpeechPcmFrame(new Int16Array(0)),
        encodeSpeechPcmFrame(Int16Array.from([-4])),
        encodeSpeechEndFrame(),
      ]),
    );
    assert.deepEqual(events, ["header 24000", [1, 2, 3], [-4]]);
  });

  it("rejects with the stream's error frame", async () => {
    await assert.rejects(
      read(
        concat([
          encodeSpeechHeaderFrame(header),
          encodeSpeechPcmFrame(Int16Array.from([1])),
          encodeSpeechErrorFrame({
            code: "SPEECH_FAILED",
            message: "Model crashed.",
          }),
        ]),
      ),
      (error) =>
        error instanceof SpeechStreamFailure &&
        error.code === "SPEECH_FAILED" &&
        error.message === "Model crashed.",
    );
  });

  it("rejects a body that ends without an end frame", async () => {
    await assert.rejects(read(encodeSpeechHeaderFrame(header)), /ended early/);
  });

  it("rejects audio before the header", async () => {
    await assert.rejects(
      read(encodeSpeechPcmFrame(Int16Array.from([1]))),
      /before its header/,
    );
  });
});

describe("readSpeechStream marks", () => {
  it("reports the text range before the audio it belongs to", async () => {
    const body = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(
          concat([
            encodeSpeechHeaderFrame(header),
            encodeSpeechMarkFrame(3, 9),
            encodeSpeechPcmFrame(Int16Array.of(1)),
            encodeSpeechEndFrame(),
          ]),
        );
        controller.close();
      },
    });
    const events: string[] = [];
    await readSpeechStream(body, {
      onHeader: () => events.push("header"),
      onMark: (start, end) => events.push(`mark ${start}-${end}`),
      onPcm: () => events.push("pcm"),
    });
    assert.deepEqual(events, ["header", "mark 3-9", "pcm"]);
  });
});

describe("PlaybackTimeline", () => {
  it("reports the chunk playing, keeping the last one through gaps", () => {
    const timeline = new PlaybackTimeline<string>();
    timeline.add(1, 1, "a");
    timeline.add(5, 1, "b");
    assert.equal(timeline.at(0.5), undefined);
    assert.equal(timeline.at(1.5), "a");
    assert.equal(timeline.at(3), "a");
    assert.equal(timeline.at(5), "b");
    timeline.clear();
    assert.equal(timeline.at(5), undefined);
  });
});

describe("segmentsInRange", () => {
  it("returns every segment the range touches", () => {
    const segments = [
      { start: 0, end: 10 },
      { start: 11, end: 20 },
      { start: 21, end: 30 },
    ];
    assert.deepEqual(segmentsInRange(segments, { start: 5, end: 15 }), [
      segments[0],
      segments[1],
    ]);
    assert.deepEqual(segmentsInRange(segments, { start: 10, end: 11 }), []);
  });
  it("cancels a stream that did not finish", async () => {
    let cancelled = false;
    const bytes = concat([encodeSpeechHeaderFrame(header)]);
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(bytes);
      },
      cancel() {
        cancelled = true;
      },
    });
    await assert.rejects(
      readSpeechStream(stream, {
        onHeader: () => {
          throw new Error("stop");
        },
        onPcm: () => {},
      }),
    );
    assert.equal(cancelled, true);
  });

  it("drops a mark whose PCM frame is empty", async () => {
    const marks: number[] = [];
    await readSpeechStream(
      body(
        concat([
          encodeSpeechHeaderFrame(header),
          encodeSpeechMarkFrame(0, 5),
          encodeSpeechPcmFrame(new Int16Array(0)),
          encodeSpeechPcmFrame(Int16Array.from([1])),
          encodeSpeechEndFrame(),
        ]),
      ),
      {
        onHeader: () => {},
        onMark: (start) => marks.push(start),
        onPcm: () => {},
      },
    );
    assert.deepEqual(marks, []);
  });
});
