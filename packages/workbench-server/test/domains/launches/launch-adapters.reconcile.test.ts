import type { LaunchRecord } from "@nervekit/contracts/launches";
import { makeTempDir, waitFor } from "@nervekit/test-kit";
import assert from "node:assert/strict";
import { access, mkdir } from "node:fs/promises";
import { join } from "node:path";
import { describe, it } from "node:test";
import { createWorkbenchLaunchResources } from "../../../src/domains/launches/adapters/workbench-launch-adapters.js";
import { WorkbenchNoticePublisher } from "../../../src/infrastructure/events/index.js";
import type { InitializedStorage } from "../../../src/infrastructure/storage-bootstrap/index.js";

const exists = (path: string) =>
  access(path).then(
    () => true,
    () => false,
  );

describe("launch adapters startup reconcile", () => {
  it("removes orphan bundles in the background and keeps a launch saved meanwhile", async (t) => {
    const home = await makeTempDir(t, "nerve-launch-reconcile-");
    const dataPath = join(home, "data");
    const orphan = join(dataPath, "launches", "launch_orphan");
    await mkdir(orphan, { recursive: true });
    const storage = {
      paths: { home, dataPath },
    } as unknown as InitializedStorage;

    const resources = createWorkbenchLaunchResources(
      storage,
      new WorkbenchNoticePublisher(),
      undefined,
      {},
    );
    const now = new Date().toISOString();
    const record: LaunchRecord = {
      id: "launch_live",
      cwd: home,
      command: "true",
      status: "running",
      readiness: { outcome: "none" },
      stdoutPath: "",
      stderrPath: "",
      logsPath: resources.repository.logsPath("launch_live"),
      startedAt: now,
      updatedAt: now,
      visibility: "background",
    };
    // Saved while the reconcile that creation started may still be scanning.
    await resources.ports.repository.save(record);

    await waitFor(async () => !(await exists(orphan)), {
      message: "orphan bundle removed",
    });
    assert.equal(await exists(join(dataPath, "launches", "launch_live")), true);
  });
});
