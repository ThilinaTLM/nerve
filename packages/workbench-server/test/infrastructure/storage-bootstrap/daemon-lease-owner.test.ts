import assert from "node:assert/strict";
import { mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { removeTree } from "@nervekit/test-kit";
import { acquireStorageHomeLock } from "../../../src/infrastructure/storage-bootstrap/home-lock.js";
import { isDaemonLeaseOwnerAlive } from "../../../src/infrastructure/storage-bootstrap/daemon-lease-owner.js";

const now = new Date("2026-12-16T09:05:00.000Z");
// Booted at 09:00.
const uptimeSeconds = 300;

test("a lease from before the current boot is stale even when its PID was reused", () => {
  const lease = {
    pid: 4289,
    startedAt: "2026-12-15T03:14:00.000Z",
    lastHeartbeatAt: "2026-12-15T17:00:00.000Z",
  };
  assert.equal(
    isDaemonLeaseOwnerAlive(lease, () => true, { now, uptimeSeconds }),
    false,
  );
});

test("a lease refreshed during the current boot defers to the process check", () => {
  const lease = {
    pid: 4289,
    startedAt: "2026-12-16T09:01:00.000Z",
    lastHeartbeatAt: "2026-12-16T09:04:55.000Z",
  };
  assert.equal(
    isDaemonLeaseOwnerAlive(lease, () => true, { now, uptimeSeconds }),
    true,
  );
  assert.equal(
    isDaemonLeaseOwnerAlive(lease, () => false, { now, uptimeSeconds }),
    false,
  );
});

test("a startup lock acquired before the current boot is reclaimed even when its PID is alive", async (t) => {
  const home = join(await mkdtemp(join(tmpdir(), "nerve-home-lock-")), "home");
  t.after(() => removeTree(dirname(home)));
  await writeFile(
    `${home}.startup.lock`,
    JSON.stringify({
      format: "nerve-storage-migration-lock",
      version: 1,
      pid: 4289,
      token: "stale",
      acquiredAt: "2000-01-01T00:00:00.000Z",
    }),
  );
  const lock = await acquireStorageHomeLock(home, {
    timeoutMs: 0,
    isProcessAlive: () => true,
  });
  await lock.release();
});
