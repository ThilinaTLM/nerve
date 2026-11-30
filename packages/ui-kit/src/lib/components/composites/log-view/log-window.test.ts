import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { createManualTimerCore, flush } from "@nervekit/test-kit";
import type {
  LogAfterPage,
  LogLine,
  LogPage,
  LogSource,
} from "./log-source.js";
import { createLogWindow, type LogWindowOptions } from "./log-window.js";

type Call = { method: "tail" | "before" | "after"; cursor?: string };

/** Lines `0..n-1`; cursors are line indexes. Requests can be held open. */
class FakeSource implements LogSource {
  lines: string[] = [];
  calls: Call[] = [];
  isLive = true;
  held = false;
  failNext: string | undefined;
  private releases: Array<() => void> = [];
  notify?: () => void;
  subscribe?: (notify: () => void) => () => void;

  constructor(count: number, push = false) {
    this.write(count);
    if (push)
      this.subscribe = (notify) => {
        this.notify = notify;
        return () => {
          if (this.notify === notify) this.notify = undefined;
        };
      };
  }

  write(count: number): void {
    const start = this.lines.length;
    for (let i = 0; i < count; i++) this.lines.push(`line ${start + i}`);
  }

  /** Resolves every held request in order. */
  async release(): Promise<void> {
    const pending = this.releases.splice(0);
    for (const resume of pending) resume();
    await flush();
  }

  private async gate(): Promise<void> {
    if (this.held) await new Promise<void>((r) => this.releases.push(r));
    if (this.failNext !== undefined) {
      const message = this.failNext;
      this.failNext = undefined;
      throw new Error(message);
    }
  }

  private page(start: number, end: number): LogPage {
    const lines: LogLine[] = this.lines
      .slice(start, end)
      .map((text, offset) => ({ key: String(start + offset), text }));
    return {
      lines,
      before: start > 0 ? String(start) : null,
      after: String(end),
    };
  }

  async tail(limit: number): Promise<LogPage> {
    this.calls.push({ method: "tail" });
    const end = this.lines.length;
    await this.gate();
    return this.page(Math.max(0, end - limit), end);
  }

  async before(cursor: string, limit: number): Promise<LogPage> {
    this.calls.push({ method: "before", cursor });
    await this.gate();
    const end = Number(cursor);
    return this.page(Math.max(0, end - limit), end);
  }

  async after(cursor: string, limit: number): Promise<LogAfterPage> {
    this.calls.push({ method: "after", cursor });
    await this.gate();
    const start = Number(cursor);
    const end = Math.min(this.lines.length, start + limit);
    return { ...this.page(start, end), more: end < this.lines.length };
  }

  live(): boolean {
    return this.isLive;
  }
}

function setup(source: LogSource, options: LogWindowOptions = {}) {
  const timers = createManualTimerCore();
  const window = createLogWindow(source, {
    pageSize: 10,
    maxLines: 30,
    pollMs: 100,
    maxPollMs: 400,
    clock: timers,
    ...options,
  });
  const keys = () => window.snapshot.lines.map((line) => Number(line.key));
  return { window, timers, keys };
}

const range = (start: number, end: number) =>
  Array.from({ length: end - start }, (_, index) => start + index);

describe("createLogWindow", () => {
  it("loads the tail on first activation and pages back to the start", async () => {
    const source = new FakeSource(25, true);
    const { window, keys } = setup(source);
    assert.equal(source.calls.length, 0);

    window.setActive(true);
    assert.equal(window.snapshot.loading, true);
    await flush();
    assert.deepEqual(keys(), range(15, 25));
    assert.equal(window.snapshot.hasMoreBefore, true);
    assert.equal(window.snapshot.following, true);

    await window.loadEarlier();
    await window.loadEarlier();
    assert.deepEqual(keys(), range(0, 25));
    assert.equal(window.snapshot.hasMoreBefore, false);
    assert.deepEqual(
      source.calls.map((call) => call.cursor ?? call.method),
      ["tail", "15", "5"],
    );
  });

  it("catches up across several pages after one hint", async () => {
    const source = new FakeSource(5, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();

    source.write(25);
    source.notify?.();
    await flush();
    assert.deepEqual(keys(), range(0, 30));
    assert.deepEqual(
      source.calls.map((call) => call.cursor ?? call.method),
      ["tail", "5", "15", "25"],
    );
  });

  it("coalesces hints that arrive while a request is in flight", async () => {
    const source = new FakeSource(5, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();

    source.held = true;
    source.write(2);
    source.notify?.();
    source.write(2);
    source.notify?.();
    source.notify?.();
    await source.release();
    await source.release();
    await source.release();
    assert.deepEqual(keys(), range(0, 9));
    assert.deepEqual(
      source.calls.map((call) => call.cursor ?? call.method),
      ["tail", "5", "9"],
    );
  });

  it("trims the oldest lines on append and pages them back in", async () => {
    const source = new FakeSource(10, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();
    await window.loadEarlier();
    assert.equal(window.snapshot.hasMoreBefore, false);

    source.write(30);
    source.notify?.();
    await flush();
    assert.deepEqual(keys(), range(10, 40));
    assert.equal(window.snapshot.hasMoreBefore, true);
    assert.equal(window.snapshot.following, true);

    await window.loadEarlier();
    assert.equal(window.snapshot.lines[0]?.key, "0");
    assert.equal(window.snapshot.lines.length, 30);
    assert.equal(window.snapshot.following, false);
  });

  it("stops following after paging back past the cap until jumping to latest", async () => {
    const source = new FakeSource(100, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();
    for (let page = 0; page < 2; page++) await window.loadEarlier();
    assert.deepEqual(keys(), range(70, 100));
    assert.equal(window.snapshot.following, true);

    await window.loadEarlier();
    assert.deepEqual(keys(), range(60, 90));
    assert.equal(window.snapshot.following, false);

    source.write(5);
    source.notify?.();
    await flush();
    assert.deepEqual(keys(), range(60, 90));
    assert.equal(
      source.calls.filter((call) => call.method === "after").length,
      0,
    );

    await window.jumpToLatest();
    assert.deepEqual(keys(), range(95, 105));
    assert.equal(window.snapshot.following, true);
    assert.equal(window.snapshot.hasMoreBefore, true);
  });

  it("drops responses that were requested before jumping to latest", async () => {
    const source = new FakeSource(100, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();
    for (let page = 0; page < 3; page++) await window.loadEarlier();
    assert.equal(window.snapshot.following, false);

    source.held = true;
    const earlier = window.loadEarlier();
    const jump = window.jumpToLatest();
    assert.equal(window.snapshot.loadingEarlier, false);
    await source.release();
    await Promise.all([earlier, jump]);
    assert.deepEqual(keys(), range(90, 100));
    assert.equal(window.snapshot.following, true);
  });

  it("drops a catch-up page that lands after a reload", async () => {
    const source = new FakeSource(10, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();

    source.held = true;
    source.write(3);
    source.notify?.();
    const reload = window.reload();
    source.held = false;
    await source.release();
    await reload;
    await flush();
    assert.deepEqual(keys(), range(3, 13));
    assert.equal(window.snapshot.error, undefined);
  });

  it("replaces a line whose key arrives again", async () => {
    const source = new FakeSource(0, true);
    const tail = source.tail.bind(source);
    source.tail = async (limit) => {
      const page = await tail(limit);
      return {
        ...page,
        lines: [{ key: "0", text: "progress 10%" }],
        after: "0",
      };
    };
    source.after = async () => ({
      lines: [
        { key: "0", text: "progress 100%" },
        { key: "1", text: "done" },
      ],
      before: null,
      after: "2",
      more: false,
    });
    const { window } = setup(source);
    window.setActive(true);
    await flush();
    window.refresh();
    await flush();
    assert.deepEqual(
      window.snapshot.lines.map((line) => line.text),
      ["progress 100%", "done"],
    );
  });

  it("polls a live source without push while active, backing off when idle", async () => {
    const source = new FakeSource(5);
    const { window, timers } = setup(source);
    window.setActive(true);
    await flush();
    const afters = () =>
      source.calls.filter((call) => call.method === "after").length;

    await timers.advance(100);
    assert.equal(afters(), 1, "polls one interval after the tail");
    await timers.advance(100);
    assert.equal(afters(), 1, "an empty poll doubles the interval");
    await timers.advance(100);
    assert.equal(afters(), 2);

    source.write(1);
    await timers.advance(400);
    assert.equal(afters(), 3);
    assert.equal(window.snapshot.lines.length, 6);
    await timers.advance(100);
    assert.equal(afters(), 4, "new lines reset the interval");

    window.setActive(false);
    assert.equal(timers.pending(), 0);
    await timers.advance(2000);
    assert.equal(afters(), 4);

    window.setActive(true);
    await flush();
    assert.equal(afters(), 5, "reactivation catches up at once");
    assert.equal(timers.pending(), 1);

    source.isLive = false;
    await timers.advance(400);
    assert.equal(timers.pending(), 0, "a finished source is not polled");
  });

  it("subscribes to push hints only while active and does not poll them", async () => {
    const source = new FakeSource(5, true);
    const { window, timers } = setup(source);
    window.setActive(true);
    await flush();
    assert.ok(source.notify);
    assert.equal(timers.pending(), 0);

    window.setActive(false);
    assert.equal(source.notify, undefined);
    window.dispose();
    window.setActive(true);
    assert.equal(source.notify, undefined);
  });

  it("reports failures and recovers by jumping to latest", async () => {
    const source = new FakeSource(5, true);
    const { window, keys, timers } = setup(source);
    source.failNext = "offline";
    window.setActive(true);
    await flush();
    assert.equal(window.snapshot.error, "offline");
    assert.deepEqual(keys(), []);

    await window.jumpToLatest();
    assert.equal(window.snapshot.error, undefined);
    assert.deepEqual(keys(), range(0, 5));

    source.failNext = "boom";
    source.write(2);
    source.notify?.();
    await flush();
    assert.equal(window.snapshot.error, "boom");
    assert.equal(timers.pending(), 1, "a failed catch-up retries");
    await timers.advance(200);
    assert.equal(window.snapshot.error, undefined);
    assert.deepEqual(keys(), range(0, 7));
  });

  it("holds appends at the cap while the reader is away, then reloads the tail", async () => {
    const source = new FakeSource(10, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();
    window.hold(true);

    source.write(30);
    source.notify?.();
    await flush();
    assert.deepEqual(keys(), range(0, 30), "fills up to the cap, never trims");
    source.notify?.();
    await flush();
    assert.equal(
      source.calls.at(-1)?.cursor,
      "20",
      "no request beyond the cap",
    );
    assert.equal(window.snapshot.following, true);

    window.hold(false);
    await flush();
    assert.deepEqual(keys(), range(30, 40));
  });

  it("catches up after a hold that held nothing back", async () => {
    const source = new FakeSource(5, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();
    window.hold(true);
    source.write(3);
    source.notify?.();
    await flush();
    window.hold(false);
    await flush();
    assert.deepEqual(keys(), range(0, 8));
    assert.equal(
      source.calls.filter((call) => call.method === "tail").length,
      1,
    );
  });

  it("keeps a failed earlier page retryable", async () => {
    const source = new FakeSource(20, true);
    const { window, keys } = setup(source);
    window.setActive(true);
    await flush();
    source.failNext = "nope";
    await window.loadEarlier();
    assert.equal(window.snapshot.earlierError, "nope");
    await window.loadEarlier();
    assert.equal(window.snapshot.earlierError, undefined);
    assert.deepEqual(keys(), range(0, 20));
  });
});
