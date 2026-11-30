/** Statistics, in-page long-task/frame recorders and CDP performance metrics. */
import type { Cdp } from "./cdp.ts";

// --- statistics -------------------------------------------------------------

export const median = (values: number[]): number => percentile(values, 50);

export function percentile(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const rank = Math.min(
    sorted.length - 1,
    Math.max(0, Math.ceil((p / 100) * sorted.length) - 1),
  );
  return sorted[rank]!;
}

export const round = (value: number, digits = 1): number =>
  Math.round(value * 10 ** digits) / 10 ** digits;

// --- in-page instrumentation ------------------------------------------------

/**
 * Installs long-task, rAF-gap and follow recorders on `window.__bench`. Times
 * are `performance.now()` values; `reset()` starts a fresh window.
 *
 * The follow probe samples the transcript after each paint (a message posted
 * from rAF runs once rendering finishes). A probe ResizeObserver, created
 * after the scroller's own, marks the end of each frame's measurement phase;
 * samples whose DOM changed after that are skipped, so the probe reads what
 * was on screen rather than a state the next frame corrects before paint. A
 * sample is stored only when it differs from the previous one.
 */
export const INSTRUMENT = `(() => {
  if (window.__bench) { window.__bench.reset(); return; }
  const b = (window.__bench = { longtasks: [], gaps: [], follow: [], start: 0, frames: 0, last: 0 });
  b.reset = () => {
    b.longtasks = []; b.gaps = []; b.follow = []; b.frames = 0; b.last = 0;
    b.start = performance.now();
  };
  new PerformanceObserver((list) => {
    for (const e of list.getEntries()) b.longtasks.push({ start: e.startTime, duration: e.duration });
  }).observe({ type: "longtask" });
  let dirty = true;
  let observed;
  let probeObserver;
  const mutations = new MutationObserver(() => { dirty = true; });
  const probe = document.createElement("div");
  probe.style.cssText = "position:fixed;left:-10px;top:0;height:1px;width:1px;pointer-events:none";
  document.body.append(probe);
  const viewport = () => observed?.isConnected && observed.getClientRects().length > 0
    ? observed
    : [...document.querySelectorAll(".virtual-scroller-viewport[role=region]")]
      .find((v) => v.getClientRects().length > 0 && v.querySelector(".virtual-scroller-row"));
  const heights = new Map();
  let previous = "";
  const sample = () => {
    const v = viewport();
    if (!v) return;
    if (v !== observed) {
      mutations.disconnect();
      mutations.observe(v, { subtree: true, childList: true, attributes: true, characterData: true });
      // Recreated per viewport so it runs after the scroller's observer.
      probeObserver?.disconnect();
      probeObserver = new ResizeObserver(() => { dirty = false; });
      probeObserver.observe(probe);
      observed = v; heights.clear(); dirty = true; return;
    }
    if (dirty) return;
    const spacer = v.firstElementChild;
    const top = spacer.getBoundingClientRect().top;
    const rows = [...spacer.children]
      .map((r) => ({ r, i: Number(r.dataset.index), k: r.dataset.itemKey, box: r.getBoundingClientRect() }))
      .sort((a, b) => a.i - b.i);
    if (rows.length === 0) return;
    let misplacedPx = 0;
    for (let n = 1; n < rows.length; n++) {
      if (rows[n].i !== rows[n - 1].i + 1) continue;
      misplacedPx = Math.max(misplacedPx, Math.abs(rows[n].box.top - rows[n - 1].box.bottom - 2));
    }
    let stepPx = 0; let stepKey = "";
    for (const row of rows) {
      const before = heights.get(row.k);
      const h = row.box.height;
      if (before !== undefined && Math.abs(h - before) > stepPx) { stepPx = Math.abs(h - before); stepKey = row.k; }
      heights.set(row.k, h);
    }
    const last = rows[rows.length - 1];
    const s = {
      at: performance.now(),
      endDistance: Math.round(v.scrollHeight - v.scrollTop - v.clientHeight),
      tailSlack: Math.round(spacer.offsetHeight - (last.box.bottom - top)),
      misplacedPx: Math.round(misplacedPx),
      stepPx: Math.round(stepPx),
      stepKey,
      lastIndex: last.i,
      lastHeight: Math.round(last.box.height),
      viewport: v.clientHeight,
    };
    const key = [s.endDistance, s.tailSlack, s.misplacedPx, s.stepPx, s.lastIndex, s.lastHeight].join();
    if (key !== previous) { previous = key; b.follow.push(s); }
  };
  const channel = new MessageChannel();
  channel.port1.onmessage = sample;
  const tick = (now) => {
    if (b.last) { const gap = now - b.last; if (gap > 50) b.gaps.push({ at: now, gap }); }
    b.last = now; b.frames++;
    dirty = true;
    probe.style.width = b.frames % 2 ? "2px" : "1px";
    channel.port2.postMessage(0);
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  b.reset();
})()`;

export interface FollowSample {
  at: number;
  endDistance: number;
  tailSlack: number;
  misplacedPx: number;
  stepPx: number;
  stepKey: string;
  lastIndex: number;
  lastHeight: number;
  viewport: number;
}

/**
 * Follow-the-end quality while streaming. `tailSlack` is the space between the
 * last row and the spacer's end; its median is the intentional end padding,
 * so deviations are estimate-only geometry visible on screen.
 */
export function summarizeFollow(samples: FollowSample[], start: number) {
  const baseline = median(samples.map((s) => s.tailSlack));
  const off = (s: FollowSample) =>
    s.endDistance > 1 ||
    Math.abs(s.tailSlack - baseline) > 1 ||
    s.misplacedPx > 1;
  const bad = samples.filter(off);
  return {
    samples: samples.length,
    tailSlackBaseline: baseline,
    offEndSamples: samples.filter((s) => s.endDistance > 1).length,
    maxEndDistance: Math.max(0, ...samples.map((s) => s.endDistance)),
    tailSlackDeviations: samples.filter(
      (s) => Math.abs(s.tailSlack - baseline) > 1,
    ).length,
    maxTailSlackDeviation: Math.max(
      0,
      ...samples.map((s) => Math.abs(s.tailSlack - baseline)),
    ),
    misplacedSamples: samples.filter((s) => s.misplacedPx > 1).length,
    maxMisplacedPx: Math.max(0, ...samples.map((s) => s.misplacedPx)),
    heightSteps: summarize(
      samples.filter((s) => s.stepPx > 0).map((s) => s.stepPx),
    ),
    heightStepsOver40px: samples.filter((s) => s.stepPx > 40).length,
    offending: bad.slice(0, 60).map((s) => ({
      ...s,
      at: round(s.at - start),
      tailSlack: s.tailSlack - baseline,
    })),
  };
}

export interface FrameStats {
  count: number;
  totalMs: number;
  p90Ms: number;
  maxMs: number;
}

export const summarize = (durations: number[]): FrameStats => ({
  count: durations.length,
  totalMs: round(durations.reduce((a, b) => a + b, 0)),
  p90Ms: round(percentile(durations, 90)),
  maxMs: round(Math.max(0, ...durations)),
});

// --- CDP performance metrics -------------------------------------------------

export async function metrics(cdp: Cdp): Promise<Record<string, number>> {
  const { metrics: list } = await cdp.send<{
    metrics: { name: string; value: number }[];
  }>("Performance.getMetrics");
  return Object.fromEntries(list.map((m) => [m.name, m.value]));
}

export function metricsDelta(
  before: Record<string, number>,
  after: Record<string, number>,
): Record<string, number> {
  const ms = (name: string) =>
    round(((after[name] ?? 0) - (before[name] ?? 0)) * 1000);
  const task = ms("TaskDuration");
  const script = ms("ScriptDuration");
  const layout = ms("LayoutDuration");
  const style = ms("RecalcStyleDuration");
  return {
    mainThreadTaskMs: task,
    scriptingMs: script,
    layoutMs: layout,
    styleMs: style,
    otherMainThreadMs: round(task - script - layout - style),
    layoutCount: (after.LayoutCount ?? 0) - (before.LayoutCount ?? 0),
    styleRecalcCount:
      (after.RecalcStyleCount ?? 0) - (before.RecalcStyleCount ?? 0),
    jsHeapUsedMb: round((after.JSHeapUsedSize ?? 0) / 1048576),
  };
}
