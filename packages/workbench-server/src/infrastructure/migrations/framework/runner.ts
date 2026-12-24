import { syncDirectory, syncFile } from "./durability.js";
import {
  applyQuarantine,
  finishPhase,
  startPhase,
  writeUpgradeReport,
  toolkitState,
} from "./toolkit.js";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { copyFile, mkdir, rm } from "node:fs/promises";
import { atomicWriteJson } from "../../storage-bootstrap/json.js";
import { storagePaths } from "../../storage-bootstrap/paths.js";
import {
  acquireStorageHomeLock,
  storageLockPath,
  type StorageHomeLock,
} from "../../storage-bootstrap/home-lock.js";
import { MIGRATION_REGISTRY } from "../steps/index.js";
import { assertFreeDisk, createStepContext } from "./context.js";
import {
  planMigrations,
  readMigrationHome,
  recordMigration,
} from "./ledger.js";
import {
  DiscardableMigrationError,
  validateRegistry,
  type MigrationProgress,
  type RegisteredStep,
  type StepContext,
} from "./step.js";
import { discardFailedItems, type MigrationFailureReport } from "./recovery.js";
import {
  manifestBackupPath,
  recoverCompletedMigrationCleanup,
} from "./cleanup.js";
import { pathExists } from "../../storage-bootstrap/json.js";

export interface MigrationOptions {
  dryRun?: boolean;
  freshHomeClass?: "standard" | "disposable";
  /** Caller must retain this lock until storage has opened / daemon is published. */
  lock?: StorageHomeLock;
  onLog?: (message: string) => void;
  onProgress?: (progress: MigrationProgress) => void;
  registry?: readonly RegisteredStep[];
}

export async function runMigrations(
  home: string,
  options: MigrationOptions = {},
): Promise<{ fresh: boolean; pending: string[] }> {
  if (options.lock && options.lock.path !== storageLockPath(home))
    throw new Error("Migration lock does not belong to this home.");
  const lock =
    options.lock ?? (await acquireStorageHomeLock(home, { timeoutMs: 0 }));
  const paths = storagePaths(home);
  let stepId: string | null = null;
  let current: { entry: RegisteredStep; context: StepContext } | undefined;
  let phase = "plan";
  const startedAt = performance.now();
  let phaseStartedAt = startedAt;
  let lastProgressAt = startedAt;
  let lastFraction = 0;
  let previous: MigrationProgress | undefined;
  const elapsed = (since: number) =>
    `${((performance.now() - since) / 1000).toFixed(1)}s`;
  const log = (message: string) => {
    const line = `[storage migration] ${message}`;
    console.error(line);
    options.onLog?.(line);
  };
  const report = (progress: MigrationProgress) => {
    const changed =
      previous?.step !== progress.step || previous?.phase !== progress.phase;
    const fraction = progress.total ? (progress.done ?? 0) / progress.total : 0;
    if (changed) {
      log(
        `${progress.step}: ${progress.label ?? progress.phase}${previous ? ` (previous: ${previous.label ?? previous.phase}, ${elapsed(phaseStartedAt)})` : ""}`,
      );
      phaseStartedAt = performance.now();
      lastProgressAt = phaseStartedAt;
      lastFraction = fraction;
    } else if (
      progress.done !== undefined &&
      progress.total !== undefined &&
      (performance.now() - lastProgressAt >= 5000 ||
        fraction - lastFraction >= 0.1)
    ) {
      log(
        `${progress.step}: ${progress.label ?? progress.phase} · ${progress.done} of ${progress.total}`,
      );
      lastProgressAt = performance.now();
      lastFraction = fraction;
    }
    previous = progress;
    phase = progress.phase;
    options.onProgress?.(progress);
  };
  try {
    const registry = options.registry ?? MIGRATION_REGISTRY;
    validateRegistry(registry);
    const { fresh, manifest } = await readMigrationHome(paths);
    const pending = fresh ? [] : planMigrations(manifest, registry);
    const result = { fresh, pending: pending.map(({ step }) => step.id) };
    if (options.dryRun) return result;
    if (pending.length)
      log(`Starting; steps pending: ${result.pending.join(", ")}`);
    if (fresh) {
      await atomicWriteJson(
        paths.manifestPath,
        {
          ...manifest,
          homeClass: options.freshHomeClass ?? "standard",
          migrations: registry.map((entry) => ({
            id: entry.step.id,
            checksum: entry.checksum,
            appliedAt: new Date().toISOString(),
          })),
        },
        0o600,
      );
    }
    const cleanupMarker = join(paths.migrationWorkPath, "cleanup-needed.json");
    if (!fresh && !pending.length) {
      await recoverCompletedMigrationCleanup(paths, manifest);
      return result;
    }
    // Admit the baseline before a step can replace/delete its old DB. The
    // original manifest is kept so a failed step can be rolled back.
    if (!fresh && !manifest.migrations) {
      await mkdir(paths.migrationWorkPath, { recursive: true, mode: 0o700 });
      if (!(await pathExists(manifestBackupPath(paths)))) {
        await copyFile(paths.manifestPath, manifestBackupPath(paths));
        syncFile(manifestBackupPath(paths));
        syncDirectory(paths.migrationWorkPath);
      }
      await atomicWriteJson(
        paths.manifestPath,
        { ...manifest, migrations: [] },
        0o600,
      );
    }
    // Recover cleanup after a crash between ledger append and scratch removal.
    // A pending rerun keeps its old ledger entry; its scratch holds the current attempt's state.
    const rerunning = new Set(pending.map(({ step }) => step.id));
    for (const applied of manifest.migrations ?? []) {
      if (rerunning.has(applied.id)) continue;
      await rm(`${paths.migrationWorkPath}/${applied.id}`, {
        recursive: true,
        force: true,
      });
    }
    for (const entry of pending) {
      stepId = entry.step.id;
      const { context, flushLog } = createStepContext(
        paths,
        stepId,
        entry.step.description,
        report,
      );
      current = { entry, context };
      await mkdir(context.scratchDir, { recursive: true, mode: 0o700 });
      await atomicWriteJson(cleanupMarker, {}, 0o600);
      const backup = join(context.scratchDir, "manifest.before.json");
      if (!(await pathExists(backup))) {
        await copyFile(paths.manifestPath, backup);
        syncFile(backup);
        syncDirectory(context.scratchDir);
      }
      try {
        if (
          await pathExists(
            join(context.scratchDir, "rollback", "progress.json"),
          )
        )
          throw new Error(
            "Storage rollback is in progress; finish restoring the previous version before retrying.",
          );
        context.fs.recoverUnit();
        if (!(await pathExists(join(context.scratchDir, "verified.json")))) {
          phase = "disk-check";
          if (entry.step.requiresFreeBytes !== undefined)
            await assertFreeDisk(home, entry.step.requiresFreeBytes);
          startPhase(context, "check");
          context.progress(
            "check",
            undefined,
            undefined,
            "Checking migration inputs",
          );
          context.ownPaths((await entry.step.ownedPaths?.(context)) ?? []);
          await entry.step.check?.(context);
          finishPhase(context);
          startPhase(context, "run");
          applyQuarantine(context);
          context.progress("run", undefined, undefined, entry.step.description);
          await entry.step.run(context);
          finishPhase(context);
          startPhase(context, "verify");
          context.progress(
            "verify",
            undefined,
            undefined,
            "Verifying migrated storage",
          );
          await entry.step.verify?.(context);
          finishPhase(context);
          await atomicWriteJson(
            join(context.scratchDir, "verified.json"),
            {
              verifiedAt: new Date().toISOString(),
            },
            0o600,
          );
        }
        context.progress(
          "commit",
          undefined,
          undefined,
          "Finishing storage upgrade",
        );
        startPhase(context, "commit");
        await entry.step.commit?.(context);
        await writeUpgradeReport(
          context,
          entry.step.id,
          entry.step.description,
        );
        await flushLog();
        context.progress(
          "ledger",
          undefined,
          undefined,
          "Recording storage upgrade",
        );
        await recordMigration(paths, entry);
      } finally {
        await flushLog();
      }
      phase = "cleanup";
      current = undefined;
      await rm(context.scratchDir, { recursive: true, force: true });
    }
    await rm(manifestBackupPath(paths), { force: true });
    await rm(cleanupMarker, { force: true });
    await rm(paths.migrationFailureReportPath, { force: true });
    if (pending.length)
      log(
        `Complete in ${elapsed(startedAt)}${previous ? ` (${previous.label ?? previous.phase}: ${elapsed(phaseStartedAt)})` : ""}`,
      );
    return result;
  } catch (error) {
    if (!options.dryRun) {
      if (current)
        await atomicWriteJson(
          join(current.context.scratchDir, "unit-dependencies.json"),
          toolkitState(current.context).dependencies,
          0o600,
        );
      const failure: MigrationFailureReport = {
        step: stepId,
        phase,
        error:
          error instanceof Error
            ? (error.stack ?? error.message)
            : String(error),
        failedAt: new Date().toISOString(),
        ...(error instanceof DiscardableMigrationError
          ? { discardable: error.items }
          : {}),
        rollbackAvailable: rollbackAvailable(current),
      };
      await atomicWriteJson(paths.migrationFailureReportPath, failure, 0o600);
      if (
        error instanceof DiscardableMigrationError &&
        current &&
        rollbackAvailable(current)
      ) {
        const ids = error.items.map((item) => item.id);
        if (ids.some((id) => !current!.context.discarded.has(id))) {
          await discardFailedItems(home, ids, {
            lock,
            registry: options.registry,
          });
          log(`Setting aside ${ids.length} failed items; continuing upgrade`);
          return await runMigrations(home, { ...options, lock });
        }
      }
    }
    if (!options.dryRun)
      log(
        `Failed: ${error instanceof Error ? error.message : String(error)}; report: ${paths.migrationFailureReportPath}`,
      );
    throw new Error(
      `${error instanceof Error ? error.message : String(error)}${options.dryRun ? "" : `\nMigration failure report: ${paths.migrationFailureReportPath}`}`,
      { cause: error },
    );
  } finally {
    if (!options.lock) await lock.release();
  }
}

function rollbackAvailable(
  current: { entry: RegisteredStep; context: StepContext } | undefined,
): boolean {
  return (
    !!current && !existsSync(join(current.context.scratchDir, "verified.json"))
  );
}
