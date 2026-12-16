import { uptime } from "node:os";
import type { DaemonFile } from "@nervekit/contracts/status";

// Covers uptime rounding and small clock corrections around boot.
const BOOT_TIME_SLACK_MS = 10_000;

interface BootClock {
  now?: Date;
  uptimeSeconds?: number;
}

/**
 * Whether a timestamp was written before the current system boot. A process
 * recorded then cannot still be running, even when its PID is alive again:
 * after an unclean reboot, login-time PIDs are often reused by unrelated
 * processes.
 */
export function recordedBeforeBoot(
  timestamp: string,
  clock: BootClock = {},
): boolean {
  const recordedAt = Date.parse(timestamp);
  const bootedAt =
    (clock.now ?? new Date()).getTime() -
    (clock.uptimeSeconds ?? uptime()) * 1000;
  return (
    Number.isFinite(recordedAt) && recordedAt < bootedAt - BOOT_TIME_SLACK_MS
  );
}

/** Whether the process recorded in a daemon.json lease may still own the home. */
export function isDaemonLeaseOwnerAlive(
  lease: Pick<DaemonFile, "pid" | "startedAt" | "lastHeartbeatAt">,
  isProcessAlive: (pid: number) => boolean,
  clock: BootClock = {},
): boolean {
  if (recordedBeforeBoot(lease.lastHeartbeatAt ?? lease.startedAt, clock))
    return false;
  return isProcessAlive(lease.pid);
}
