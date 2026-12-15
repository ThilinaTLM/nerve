import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { createManualTimerCore } from "@nervekit/test-kit";
import { createIdleTimer } from "./idle-timer.js";
import {
  bufferedSpans,
  formatByteSize,
  formatMediaTime,
  mediaPositionText,
} from "./media-format.js";
import { mediaKeyAction } from "./media-keys.js";
import { claimPlayback, registerPlayback } from "./media-playback.js";

describe("media time", () => {
  it("formats clocks and switches to hours with the reference", () => {
    assert.equal(formatMediaTime(0), "0:00");
    assert.equal(formatMediaTime(42.9), "0:42");
    assert.equal(formatMediaTime(754), "12:34");
    assert.equal(formatMediaTime(3723), "1:02:03");
    assert.equal(formatMediaTime(12, 3600), "0:00:12");
    assert.equal(formatMediaTime(Number.NaN), "0:00");
  });

  it("speaks the position against the duration", () => {
    assert.equal(mediaPositionText(12, 42), "0:12 of 0:42");
    assert.equal(mediaPositionText(12, Number.NaN), "0:12");
  });

  it("formats byte sizes", () => {
    assert.equal(formatByteSize(820), "820 B");
    assert.equal(formatByteSize(13_002_342), "12.4 MB");
    assert.equal(formatByteSize(2 * 1024 ** 3), "2.0 GB");
  });

  it("clamps and sorts buffered ranges", () => {
    const ranges = [
      [30, 50],
      [0, 10],
      [5, 5],
    ];
    const timeRanges = {
      length: ranges.length,
      start: (index: number) => ranges[index]![0]!,
      end: (index: number) => ranges[index]![1]!,
    };
    assert.deepEqual(bufferedSpans(timeRanges, 40), [
      { start: 0, end: 10 },
      { start: 30, end: 40 },
    ]);
    assert.deepEqual(bufferedSpans(timeRanges, Number.NaN), []);
  });
});

describe("media keys", () => {
  const press = (key: string, extra: Partial<KeyboardEvent> = {}) => ({
    key,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    ...extra,
  });

  it("maps the player shortcuts", () => {
    const video = { video: true };
    assert.deepEqual(mediaKeyAction(press(" "), video), {
      kind: "toggle-play",
    });
    assert.deepEqual(mediaKeyAction(press("K"), video), {
      kind: "toggle-play",
    });
    assert.deepEqual(mediaKeyAction(press("ArrowLeft"), video), {
      kind: "seek-by",
      seconds: -5,
    });
    assert.deepEqual(mediaKeyAction(press("l"), video), {
      kind: "seek-by",
      seconds: 10,
    });
    assert.deepEqual(mediaKeyAction(press("."), video), {
      kind: "step-frame",
      direction: 1,
    });
    assert.deepEqual(mediaKeyAction(press("End"), video), {
      kind: "seek-to",
      position: "end",
    });
  });

  it("leaves modified keys to the app and drops picture keys for audio", () => {
    assert.equal(
      mediaKeyAction(press("f", { ctrlKey: true }), { video: true }),
      undefined,
    );
    assert.equal(mediaKeyAction(press("f"), { video: false }), undefined);
    assert.equal(mediaKeyAction(press(","), { video: false }), undefined);
    assert.deepEqual(mediaKeyAction(press("m"), { video: false }), {
      kind: "toggle-mute",
    });
  });
});

describe("idle timer", () => {
  it("goes idle after the delay only while enabled, and activity resets it", async () => {
    const clock = createManualTimerCore();
    const changes: boolean[] = [];
    const timer = createIdleTimer({
      delayMs: 2500,
      clock,
      onChange: (idle) => changes.push(idle),
    });
    await clock.advance(5000);
    assert.deepEqual(changes, []);

    timer.setEnabled(true);
    await clock.advance(2000);
    timer.activity();
    await clock.advance(2000);
    assert.deepEqual(changes, []);
    await clock.advance(500);
    assert.deepEqual(changes, [true]);

    timer.activity();
    assert.deepEqual(changes, [true, false]);
    timer.setEnabled(false);
    await clock.advance(5000);
    assert.deepEqual(changes, [true, false]);
    timer.hide();
    assert.deepEqual(changes, [true, false]);
    timer.dispose();
    assert.equal(clock.pending(), 0);
  });
});

describe("single playback", () => {
  it("pauses the other players when one starts", () => {
    const player = () => ({
      paused: false,
      pause() {
        this.paused = true;
      },
    });
    const first = player();
    const second = player();
    const unregisterFirst = registerPlayback(first);
    const unregisterSecond = registerPlayback(second);
    claimPlayback(second);
    assert.equal(first.paused, true);
    assert.equal(second.paused, false);

    unregisterFirst();
    first.paused = false;
    claimPlayback(second);
    assert.equal(first.paused, false);
    unregisterSecond();
  });
});
