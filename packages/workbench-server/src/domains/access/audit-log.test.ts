import assert from "node:assert/strict";
import { join } from "node:path";
import { it } from "node:test";
import { makeTempDir } from "@nervekit/test-kit";
import { AccessAuditLog } from "./audit-log.js";

void it("clearing leaves only an entry naming who cleared the trail", async (t) => {
  const path = join(await makeTempDir(t), "logs", "access-audit.jsonl");
  let now = 1;
  const log = new AccessAuditLog(path, { now: () => now++ });
  await log.record({ type: "pair", deviceName: "Phone" });
  await log.record({ type: "failed", ip: "10.0.0.2" });

  await log.clear({ deviceId: "d1", deviceName: "Laptop" });

  const events = await log.recent();
  assert.deepEqual(
    events.map(({ type, deviceId, deviceName }) => ({
      type,
      deviceId,
      deviceName,
    })),
    [{ type: "cleared", deviceId: "d1", deviceName: "Laptop" }],
  );
});
