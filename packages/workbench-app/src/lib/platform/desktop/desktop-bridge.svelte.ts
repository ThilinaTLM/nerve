import { setClipboardBackend } from "@nervekit/ui-kit/browser/clipboard";

export interface DesktopWindowState {
  maximized: boolean;
  focused: boolean;
}

export interface DesktopWindowAppearance {
  /** Theme background as `#rrggbb`. */
  background: string;
  dark: boolean;
}

export interface DesktopNotificationPayload {
  title: string;
  body?: string;
  urgency?: "normal" | "attention";
}

export interface DesktopProjectEntryTarget {
  projectId: string;
  relativePath: string;
}

export interface NerveDesktopBridge {
  kind: "electron";
  platform: string;
  /** Present only for `pnpm desktop:dev` instances. */
  development?: { slot: number };
  window: {
    minimize: () => Promise<void>;
    toggleMaximize: () => Promise<void>;
    close: (options?: { closeToTray?: boolean }) => Promise<void>;
    getState: () => Promise<DesktopWindowState>;
    /** Optional on older desktop shells. Reports the active theme for the next launch's first paint. */
    setTheme?: (appearance: DesktopWindowAppearance) => Promise<void>;
    onStateChange: (
      listener: (state: DesktopWindowState) => void,
    ) => () => void;
  };
  daemon: {
    getCapability: () => Promise<{
      mode?: "local" | "remote";
      owned: boolean;
      canRestart: boolean;
    }>;
    restart: () => Promise<{ ok: true }>;
  };
  settings: {
    setCloseToTray: (closeToTray: boolean) => Promise<void>;
  };
  app: {
    reportRendererCoreReady: () => Promise<{ ok: true }>;
    /** Normal app quit; stops an owned daemon. */
    quit: () => Promise<{ ok: true }>;
    /** Dock/taskbar badge; 0 clears it. Best effort per platform. */
    setBadgeCount: (count: number) => Promise<{ applied: boolean }>;
    onQuitStarted: (listener: () => void) => () => void;
  };
  notifications: {
    show: (payload: DesktopNotificationPayload) => Promise<{ shown: boolean }>;
  };
  clipboard: {
    readText: () => Promise<string>;
    writeText: (text: string) => Promise<{ ok: true }>;
    /** PNG bytes. Optional on older desktop shells. */
    writeImage?: (png: Uint8Array) => Promise<{ ok: true }>;
  };
  /** Optional on older desktop shells. */
  dialog?: {
    pickDirectory: (options?: {
      defaultPath?: string;
      title?: string;
    }) => Promise<{ path?: string }>;
  };
  files: {
    /** Optional on older desktop shells. */
    onOpenPathRequest?: (listener: (paths: string[]) => void) => () => void;
    getPathForFile: (file: File) => string;
    openProjectEntry: (
      target: DesktopProjectEntryTarget,
    ) => Promise<{ ok: true }>;
    revealProjectEntry: (
      target: DesktopProjectEntryTarget,
    ) => Promise<{ ok: true }>;
    trashProjectEntry: (
      target: DesktopProjectEntryTarget,
    ) => Promise<{ ok: true }>;
  };
}

declare global {
  interface Window {
    nerveDesktop?: NerveDesktopBridge;
  }
}

const initialDesktopBridge = getDesktopBridge();

export const desktopRuntime = $state<{
  isDesktop: boolean;
  platform?: string;
  developmentSlot?: number;
  quitting: boolean;
  windowState: DesktopWindowState;
}>({
  isDesktop: initialDesktopBridge !== undefined,
  platform: initialDesktopBridge?.platform,
  developmentSlot: initialDesktopBridge?.development?.slot,
  quitting: false,
  windowState: {
    maximized: false,
    focused: true,
  },
});

export function getDesktopBridge(): NerveDesktopBridge | undefined {
  if (typeof window === "undefined") return undefined;
  return window.nerveDesktop?.kind === "electron"
    ? window.nerveDesktop
    : undefined;
}

export function isDesktopApp(): boolean {
  return getDesktopBridge() !== undefined;
}

export function initializeDesktopRuntime(): () => void {
  const bridge = getDesktopBridge();
  desktopRuntime.isDesktop = bridge !== undefined;
  desktopRuntime.platform = bridge?.platform;
  desktopRuntime.developmentSlot = bridge?.development?.slot;
  if (!bridge) return () => undefined;

  // The web Clipboard API is unreliable in Electron; ui-kit copy actions
  // (code, images, video frames) write through the shell instead.
  const { writeImage } = bridge.clipboard;
  setClipboardBackend({
    writeText: async (text) => void (await bridge.clipboard.writeText(text)),
    writeImage: writeImage
      ? async (png) => void (await writeImage(png))
      : undefined,
  });

  let unsubscribeWindowState: () => void = () => undefined;
  let unsubscribeQuitStarted: () => void = () => undefined;
  void bridge.window
    .getState()
    .then((state) => {
      desktopRuntime.windowState = state;
    })
    .catch(() => undefined);

  unsubscribeWindowState = bridge.window.onStateChange((state) => {
    desktopRuntime.windowState = state;
  });
  unsubscribeQuitStarted = bridge.app.onQuitStarted(() => {
    desktopRuntime.quitting = true;
  });

  return () => {
    unsubscribeWindowState();
    unsubscribeQuitStarted();
    setClipboardBackend({});
  };
}

export async function quitDesktopApp(): Promise<void> {
  await getDesktopBridge()?.app.quit();
}

export async function minimizeDesktopWindow(): Promise<void> {
  await getDesktopBridge()?.window.minimize();
}

export async function toggleMaximizeDesktopWindow(): Promise<void> {
  await getDesktopBridge()?.window.toggleMaximize();
}

export function reportDesktopWindowAppearance(
  appearance: DesktopWindowAppearance,
): void {
  void getDesktopBridge()
    ?.window.setTheme?.(appearance)
    .catch(() => undefined);
}

export async function closeDesktopWindow(options?: {
  closeToTray?: boolean;
}): Promise<void> {
  await getDesktopBridge()?.window.close(options);
}

export async function getDesktopDaemonCapability(): Promise<{
  mode?: "local" | "remote";
  owned: boolean;
  canRestart: boolean;
}> {
  return (
    (await getDesktopBridge()?.daemon.getCapability()) ?? {
      owned: false,
      canRestart: false,
    }
  );
}

export async function isLocalDesktopDaemon(): Promise<boolean> {
  const bridge = getDesktopBridge();
  if (!bridge) return false;
  try {
    return (await bridge.daemon.getCapability()).mode === "local";
  } catch {
    return false;
  }
}

export async function restartDesktopDaemon(): Promise<boolean> {
  const bridge = getDesktopBridge();
  if (!bridge) return false;
  await bridge.daemon.restart();
  return true;
}

export async function syncDesktopCloseToTray(
  closeToTray: boolean,
): Promise<void> {
  await getDesktopBridge()?.settings.setCloseToTray(closeToTray);
}

export async function showDesktopNotification(
  payload: DesktopNotificationPayload,
): Promise<{ shown: boolean }> {
  const bridge = getDesktopBridge();
  if (!bridge) return { shown: false };
  return bridge.notifications.show(payload).catch(() => ({ shown: false }));
}

export async function setDesktopBadgeCount(count: number): Promise<void> {
  await getDesktopBridge()
    ?.app.setBadgeCount(count)
    .catch(() => undefined);
}
