import assert from "node:assert/strict";
import test from "node:test";
import {
  followScrollTop,
  isScrollKey,
  pressOnScrollbar,
  readPointDirection,
  viewportStartBlock,
} from "./read-aloud-follow";

const viewport = { scrollTop: 500, viewportHeight: 1000 };

void test("followScrollTop leaves a read point inside the band alone", () => {
  assert.equal(
    followScrollTop({ ...viewport, point: { top: 300, bottom: 340 } }),
    undefined,
  );
});

void test("followScrollTop brings a point below the band to its top", () => {
  assert.equal(
    followScrollTop({ ...viewport, point: { top: 680, bottom: 720 } }),
    500 + 680 - 200,
  );
});

void test("followScrollTop brings a point above the band down to it, not past the start", () => {
  assert.equal(
    followScrollTop({ ...viewport, point: { top: 50, bottom: 90 } }),
    350,
  );
  assert.equal(
    followScrollTop({
      scrollTop: 20,
      viewportHeight: 1000,
      point: { top: -400, bottom: -360 },
    }),
    0,
  );
});

void test("followScrollTop keeps a point taller than the band while its top is in it", () => {
  assert.equal(
    followScrollTop({ ...viewport, point: { top: 250, bottom: 1400 } }),
    undefined,
  );
  assert.equal(
    followScrollTop({ ...viewport, point: { top: 900, bottom: 2400 } }),
    1200,
  );
});

void test("readPointDirection points to the side of the viewport's middle", () => {
  assert.equal(readPointDirection({ top: -300, bottom: -260 }, 800), "up");
  assert.equal(readPointDirection({ top: 900, bottom: 940 }, 800), "down");
});

void test("viewportStartBlock starts at the top of a document scrolled to the top", () => {
  assert.equal(
    viewportStartBlock({
      scrollTop: 0,
      viewportHeight: 600,
      blocks: [
        { top: -50, bottom: -10 },
        { top: 20, bottom: 60 },
      ],
    }),
    0,
  );
});

void test("viewportStartBlock takes the first block whose top is in view", () => {
  assert.equal(
    viewportStartBlock({
      scrollTop: 400,
      viewportHeight: 600,
      blocks: [
        { top: -300, bottom: -100 },
        { top: -100, bottom: 40 },
        { top: 60, bottom: 200 },
      ],
    }),
    2,
  );
});

void test("viewportStartBlock falls back to the block spanning the viewport", () => {
  assert.equal(
    viewportStartBlock({
      scrollTop: 400,
      viewportHeight: 600,
      blocks: [
        { top: -900, bottom: -700 },
        { top: -650, bottom: 1500 },
      ],
    }),
    1,
  );
});

void test("manual scroll input: scroll keys and scrollbar presses", () => {
  assert.equal(isScrollKey("PageDown"), true);
  assert.equal(isScrollKey(" "), true);
  assert.equal(isScrollKey("a"), false);
  const size = { clientWidth: 400, clientHeight: 300 };
  assert.equal(pressOnScrollbar({ ...size, offsetX: 405, offsetY: 10 }), true);
  assert.equal(pressOnScrollbar({ ...size, offsetX: 10, offsetY: 302 }), true);
  assert.equal(pressOnScrollbar({ ...size, offsetX: 10, offsetY: 10 }), false);
});
