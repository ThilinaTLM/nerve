import {
  checkHomeAdmission,
  readCurrentSettingsForBootstrap,
} from "@nervekit/workbench-server";
import { ensureDaemon } from "../daemon/composition.js";
import { registerDesktopIpc } from "../ipc/register-desktop-ipc.js";
import { showDesktopNotification } from "../ipc/notifications-ipc.js";
import { desktopLog } from "../logging.js";
import { installDesktopPerformanceMonitor } from "../performance/performance-monitor.js";
import {
  app,
  BrowserWindow,
  ipcMain,
  nativeTheme,
  powerMonitor,
  session,
  type BrowserWindowType,
} from "../platform/electron/electron-api.js";
import {
  configureDesktopNetworkSession,
  redactUrlForLog,
} from "../platform/electron/network-session.js";
import {
  installDaemonCookie,
  refreshDesktopSettingsFromDaemon,
} from "../settings/desktop-settings.js";
import { createTrayController } from "../tray/tray.js";
import { createWindowAppearanceStore } from "../window/window-appearance.js";
import { createDesktopMainWindow } from "../window/main-window.js";
import { restartGpuProcess } from "../window/gpu-process.js";
import {
  installWindowHealthMonitor,
  type WindowRecoveryStep,
} from "../window/window-health.js";
import { parseDevelopmentSlot } from "./development-marker.js";
import { installNavigationGuards } from "../window/navigation-guards.js";
import {
  resolveAppIconPath,
  resolvePreloadPath,
} from "../window/preload-paths.js";
import {
  DesktopRuntime,
  type DesktopRuntimeOptions,
} from "./desktop-runtime.js";
import type { DesktopRuntimePorts } from "./desktop-runtime-ports.js";

const ipcChannels = [
  "desktop.window.minimize",
  "desktop.window.toggleMaximize",
  "desktop.window.close",
  "desktop.window.getState",
  "desktop.window.setTheme",
  "desktop.settings.setCloseToTray",
  "desktop.notifications.show",
  "desktop.dialog.pickDirectory",
  "desktop.files.subscribeOpenPathRequests",
  "desktop.files.unsubscribeOpenPathRequests",
  "desktop.files.openProjectEntry",
  "desktop.files.revealProjectEntry",
  "desktop.files.trashProjectEntry",
  "desktop.daemon.getCapability",
  "desktop.daemon.restart",
  "desktop.clipboard.readText",
  "desktop.clipboard.writeText",
  "desktop.clipboard.writeImage",
  "desktop.startup.retry",
  "desktop.startup.openHome",
  "desktop.startup.copyDiagnostics",
  "desktop.startup.rendererCoreReady",
  "desktop.app.quit",
  "desktop.app.setBadgeCount",
] as const;

export function createDesktopRuntime(
  options: DesktopRuntimeOptions,
): DesktopRuntime {
  return new DesktopRuntime(options, createDesktopRuntimePorts());
}

export function createDesktopRuntimePorts(): DesktopRuntimePorts {
  // Electron profile data (not NERVE_HOME): purely a native-shell paint hint.
  const windowAppearance = createWindowAppearanceStore(app.getPath("userData"));
  return {
    application: {
      whenReady: () => app.whenReady(),
      onSecondInstance: (listener) => {
        app.on("second-instance", listener);
        return () => app.removeListener("second-instance", listener);
      },
      onActivate: (listener) => {
        app.on("activate", listener);
        return () => app.removeListener("activate", listener);
      },
      onWindowAllClosed: (listener) => {
        app.on("window-all-closed", listener);
        return () => app.removeListener("window-all-closed", listener);
      },
      onChildProcessGone: (listener) => {
        const wrapped = (_event: unknown, details: unknown) =>
          listener(details as Record<string, unknown>);
        app.on("child-process-gone", wrapped);
        return () => app.removeListener("child-process-gone", wrapped);
      },
      onBeforeQuit: (listener) => {
        app.on("before-quit", listener);
        return () => app.removeListener("before-quit", listener);
      },
      quit: () => app.quit(),
      getAppMetrics: () => app.getAppMetrics(),
      platform: process.platform,
      architecture: process.arch,
      electronVersion: process.versions.electron,
      chromeVersion: process.versions.chrome,
      version: app.getVersion(),
    },
    signals: {
      onSignal: (signal, listener) => {
        process.on(signal, listener);
        return () => process.removeListener(signal, listener);
      },
    },
    windows: {
      getAllWindows: () => BrowserWindow.getAllWindows(),
      appearance: windowAppearance.current,
      createMainWindow: (windowOptions) => {
        const window = createDesktopMainWindow(windowOptions, {
          createWindow: (browserWindowOptions) =>
            new BrowserWindow(browserWindowOptions),
          windowAppearance: windowAppearance.current,
          resolveAppIconPath,
          resolvePreloadPath,
          platform: process.platform,
          developmentSlot: parseDevelopmentSlot(
            process.env.NERVE_DESKTOP_DEV_SLOT,
          ),
          log: desktopLog,
          redactUrl: redactUrlForLog,
          installNavigationGuards,
        });
        installWindowHealthMonitor({
          window,
          powerMonitor,
          ipcMain,
          log: desktopLog,
          diagnose: () => describeGraphicsProcesses(window),
          recover: (step) =>
            recoverStalledWindow(step, windowOptions.recreateMainWindow),
        });
        return window;
      },
    },
    nativeTheme: {
      onUpdated: (listener) => {
        nativeTheme.on("updated", listener);
        return () => nativeTheme.removeListener("updated", listener);
      },
    },
    checkHomeAdmission,
    readCurrentSettings: readCurrentSettingsForBootstrap,
    configureNetworkSession: () =>
      configureDesktopNetworkSession(session.defaultSession, desktopLog),
    acquireDaemon: ensureDaemon,
    installDaemonCookie,
    refreshDesktopSettings: refreshDesktopSettingsFromDaemon,
    registerIpc: (ipcOptions) => {
      registerDesktopIpc({ ...ipcOptions, windowAppearance });
      return () => {
        for (const channel of ipcChannels) ipcMain.removeHandler(channel);
      };
    },
    showDesktopNotification,
    createTray: createTrayController,
    installPerformanceMonitor: installDesktopPerformanceMonitor,
    now: Date.now,
  };
}

/**
 * Shows whether a stalled renderer is busy (high CPU) or blocked, for example
 * waiting on a wedged GPU process (near-zero CPU).
 */
function describeGraphicsProcesses(
  window: BrowserWindowType,
): Record<string, unknown> {
  try {
    return {
      rendererPid: window.webContents.getOSProcessId(),
      gpuCompositing: app.getGPUFeatureStatus().gpu_compositing,
      processes: app.getAppMetrics().map((metric) => ({
        pid: metric.pid,
        type: metric.type,
        cpuPercent: Math.round(metric.cpu.percentCPUUsage),
        idleWakeupsPerSecond: metric.cpu.idleWakeupsPerSecond,
      })),
    };
  } catch (error) {
    return { error: String(error) };
  }
}

function recoverStalledWindow(
  step: WindowRecoveryStep,
  recreateMainWindow: () => Promise<void>,
): void {
  if (step === "restart-gpu") {
    try {
      const pid = restartGpuProcess({
        getAppMetrics: () => app.getAppMetrics(),
        kill: (target, signal) => process.kill(target, signal),
      });
      void desktopLog("info", "window-health", "Restarted GPU process", {
        context: { pid },
      });
    } catch (error) {
      void desktopLog(
        "error",
        "window-health",
        "Failed to restart GPU process",
        {
          error,
        },
      );
    }
    return;
  }
  void recreateMainWindow().catch((error: unknown) => {
    void desktopLog(
      "error",
      "window-health",
      "Failed to recreate main window",
      {
        error,
      },
    );
  });
}
