import assert from "node:assert/strict";
import { test } from "node:test";
import { createManualTimerCore, flush } from "@nervekit/test-kit";
import { OnDemandEngine, type LoadableEngine } from "./on-demand-engine.js";

void test("asking for another pack while one loads abandons the first load", async () => {
  const loads: Array<{ pack: string; signal?: AbortSignal; open: () => void }> =
    [];
  const engine = new OnDemandEngine<
    LoadableEngine & { pack: string },
    { packId: string }
  >({
    catalog: [],
    create: (resolved) => ({
      pack: resolved.packId,
      load: (signal) =>
        new Promise<void>((resolve, reject) => {
          signal?.addEventListener("abort", () => reject(signal.reason), {
            once: true,
          });
          loads.push({ pack: resolved.packId, signal, open: resolve });
        }),
      unload: async () => undefined,
    }),
    isActive: () => false,
    stopActive: async () => undefined,
    loadFailed: (message) => new Error(message),
    onChanged: () => undefined,
    warn: () => undefined,
    clock: createManualTimerCore(),
  });
  const caller = new AbortController();
  const a = engine.ensureLoaded({ packId: "a" }, caller.signal);
  const aSettled = a.catch(() => undefined);
  await Promise.resolve();
  const b = engine.ensureLoaded({ packId: "b" }, caller.signal);
  await flush();
  assert.equal(loads[0]?.signal?.aborted, true);
  loads.find((load) => load.pack === "b")?.open();
  assert.equal((await b).pack, "b");
  await aSettled;
  assert.equal(engine.stateFor("b").state, "ready");
});
