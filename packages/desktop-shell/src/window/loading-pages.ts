import {
  DaemonStartupError,
  isHomeOwnedElsewhereError,
} from "../daemon/diagnostics.js";
import { homeAdmissionFailureKind } from "@nervekit/contracts/settings";
import {
  STARTUP_SPLASH_STYLES,
  startupSplashMarkup,
} from "./startup-splash-document.js";
import { escapeHtml } from "./html.js";
import {
  DEFAULT_WINDOW_APPEARANCE,
  type WindowAppearance,
} from "./window-appearance.js";

export class ShellPageUrlRegistry {
  #activeUrl: string | undefined;

  create(html: string): string {
    const url = createDataUrl(html);
    this.#activeUrl = url;
    return url;
  }

  isTrusted(rawUrl: string): boolean {
    return rawUrl === this.#activeUrl;
  }

  clear(): void {
    this.#activeUrl = undefined;
  }
}

export function createDataUrl(html: string): string {
  return `data:text/html;charset=utf-8,${encodeURIComponent(html)}`;
}

export interface LoadingPageOptions {
  status?: string;
  /** The renderer's last reported theme; defaults to the nerve-dark theme. */
  appearance?: WindowAppearance;
  /** Shown in the splash footer. */
  version?: string;
}

export function loadingHtml(options: LoadingPageOptions = {}): string {
  const { status = "Starting local services", appearance, version } = options;
  return `<!doctype html>
<html lang="en" ${modeAttribute(appearance)}>
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:" />
    <title>Nerve</title>
    <style>${shellStyles(appearance)}</style>
  </head>
  <body>
${startupSplashMarkup(status, version)}
  </body>
</html>`;
}

export interface ErrorPageOptions {
  retry?: boolean;
  title?: string;
  summary?: string;
  appearance?: WindowAppearance;
}

export function startupErrorRetryable(error: unknown): boolean {
  if (homeAdmissionFailureKind(error)) return false;
  if (isHomeOwnedElsewhereError(error)) return true;
  const failure = structuredStartupFailure(error);
  return failure
    ? failure.retryable
    : error instanceof DaemonStartupError && error.retryable;
}

export function errorHtml(
  error: unknown,
  dataDir = "~/.nerve",
  options: ErrorPageOptions = {},
): string {
  const admission = homeAdmissionFailureKind(error);
  const homeOwnedElsewhere = !admission && isHomeOwnedElsewhereError(error);
  const failure = structuredStartupFailure(error);
  const message = failure
    ? [
        failure.message,
        `Code: ${failure.code}`,
        `Phase: ${failure.phase}`,
        failure.stepId ? `Step: ${failure.stepId}` : undefined,
      ]
        .filter(Boolean)
        .join("\n")
    : error instanceof Error
      ? error.message
      : String(error);
  const daemonOutput =
    error !== null &&
    typeof error === "object" &&
    "daemonOutput" in error &&
    typeof error.daemonOutput === "string"
      ? error.daemonOutput
      : undefined;
  const diagnostics =
    daemonOutput && !message.includes(daemonOutput)
      ? `${message}\n\nDaemon output:\n${daemonOutput}`
      : message;
  const retry = !admission && (options.retry ?? failure?.retryable ?? false);
  const title = homeOwnedElsewhere
    ? "Nerve is already running"
    : (options.title ??
      (admission === "too_old"
        ? "This Nerve home needs an older upgrade"
        : admission
          ? "This Nerve home could not be opened"
          : "Nerve is unavailable"));
  const summary = homeOwnedElsewhere
    ? "Another Nerve process is using this home folder and isn't responding. Quit it or wait for it to finish starting, then try again."
    : (options.summary ??
      (admission === "too_old"
        ? "To keep your conversation history, run Nerve 0.34.1 once, then reopen this version."
        : admission
          ? "The home metadata is damaged or unrecognized."
          : retry
            ? "Nerve could not connect to its local service. You can try again without closing the app."
            : "Nerve's local service stopped. The technical details show what went wrong."));
  const escapedDataDir = escapeHtml(dataDir);
  const damaged = admission !== undefined && admission !== "too_old";
  const admissionMarkup = admission
    ? `<div class="note">
        <p>Close Nerve, delete or move this folder, then reopen Nerve to start with an empty home.</p>
        <p class="path">Home folder: ${escapedDataDir}</p>
      </div>`
    : "";
  // Quiet escape first, then secondary actions, then the way forward.
  const actions = [
    `<button id="quit" class="ghost" type="button">Quit Nerve</button>`,
    `<button id="copy-diagnostics" class="outline" type="button">Copy diagnostics</button>`,
    damaged
      ? `<button id="open-home" class="outline" type="button">Open folder</button>`
      : "",
    retry
      ? `<button id="startup-retry" class="primary" type="button">Try again</button>`
      : "",
  ].join("");
  const retryScript = retry
    ? `
      document.getElementById("startup-retry")?.addEventListener("click", () => {
        const button = document.getElementById("startup-retry");
        if (button instanceof HTMLButtonElement) button.disabled = true;
        const status = document.getElementById("startup-error-status");
        if (status) status.textContent = "Trying again…";
        const reset = () => {
          if (button instanceof HTMLButtonElement) button.disabled = false;
          if (status) status.textContent = "Retry could not be started. Please try again.";
        };
        Promise.resolve(window.nerveDesktop?.app.retryStartup())
          .then((result) => { if (!result?.accepted) reset(); })
          .catch(reset);
      });`
    : "";
  return `<!doctype html>
<html lang="en" ${modeAttribute(options.appearance)}>
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:" />
    <title>Nerve startup error</title>
    <style>${shellStyles(options.appearance)}</style>
  </head>
  <body>
    <main class="error">
      <div class="heading">
        <h1 class="error-title">${escapeHtml(title)}</h1>
        <p id="startup-error-status" class="status">${escapeHtml(summary)}</p>
      </div>
      ${admissionMarkup}
      <details>
        <summary>Technical details</summary>
        <pre>${escapeHtml(diagnostics)}</pre>
        <p class="path">Logs: ${escapedDataDir}/logs</p>
      </details>
      <div class="actions">${actions}</div>
    </main>
    <script>
      const copy = document.getElementById("copy-diagnostics");
      copy?.addEventListener("click", () => {
        Promise.resolve(window.nerveDesktop?.app.copyStartupDiagnostics()).then(() => {
          copy.textContent = "Copied";
          setTimeout(() => (copy.textContent = "Copy diagnostics"), 1500);
        });
      });
      document.getElementById("quit")?.addEventListener("click", () => window.nerveDesktop?.app.quit());
      document.getElementById("open-home")?.addEventListener("click", () => window.nerveDesktop?.app.openHomeFolder());${retryScript}
    </script>
  </body>
</html>`;
}

interface StructuredStartupFailure {
  code: string;
  phase: string;
  message: string;
  retryable: boolean;
  stepId?: string;
}

function structuredStartupFailure(
  error: unknown,
): StructuredStartupFailure | undefined {
  if (error === null || typeof error !== "object" || !("failure" in error)) {
    return undefined;
  }
  const failure = error.failure;
  if (
    failure === null ||
    typeof failure !== "object" ||
    !("code" in failure) ||
    typeof failure.code !== "string" ||
    !("phase" in failure) ||
    typeof failure.phase !== "string" ||
    !("message" in failure) ||
    typeof failure.message !== "string" ||
    !("retryable" in failure) ||
    typeof failure.retryable !== "boolean"
  ) {
    return undefined;
  }
  return {
    code: failure.code,
    phase: failure.phase,
    message: failure.message,
    retryable: failure.retryable,
    stepId:
      "stepId" in failure && typeof failure.stepId === "string"
        ? failure.stepId
        : undefined,
  };
}

function modeAttribute(appearance = DEFAULT_WINDOW_APPEARANCE): string {
  return `data-mode="${appearance.dark ? "dark" : "light"}"`;
}

function shellStyles(appearance = DEFAULT_WINDOW_APPEARANCE): string {
  // Mirrors the shadcn theme tokens from packages/ui-kit/src/styles/theme.css
  // so the pre-daemon shell matches the workbench in both light and dark.
  return `
    :root {
      color-scheme: light;
      --background: oklch(0.965 0.012 92);
      --foreground: oklch(0.3438 0.0269 95.7);
      --primary: oklch(0.57 0.1375 39);
      --muted-foreground: oklch(0.4867 0.02347 95.27);
      --border: oklch(0.8594 0.01453 93.16);
      --destructive: oklch(0.5 0.19 27);
      --radius: 0.375rem;
      --radius-lg: 0.375rem;
      --font-sans: "Outfit", ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      --font-mono: "Iosevka", ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
      --text-ui: 0.8125rem;
      --text-title: 1rem;
      --splash-bg: var(--background);
      --splash-fg: var(--foreground);
      --splash-primary: var(--primary);
      --splash-muted: var(--muted-foreground);
      --splash-border: var(--border);
      --splash-font-sans: var(--font-sans);
      font-family: var(--font-sans);
      text-rendering: optimizeLegibility;
      font-kerning: normal;
    }
    :root[data-mode="dark"] {
        color-scheme: dark;
        --background: oklch(0.264 0.018 80);
        --foreground: oklch(0.9 0.012 95);
        --primary: oklch(0.6724 0.1308 38.8);
        --muted-foreground: oklch(0.7919 0.01294 91.49);
        --border: oklch(0.3848 0.01679 82.01);
        --destructive: oklch(0.8 0.114 25.5);
    }
    /* The active theme's own background, which may differ from nerve-dark/light. */
    :root[data-mode] { --background: ${appearance.background}; }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      min-height: 100vh;
      display: grid;
      place-items: center;
      background: var(--background);
      color: var(--foreground);
      user-select: none;
      -webkit-app-region: drag;
    }
    main {
      width: min(34rem, calc(100vw - 3rem));
      display: grid;
      padding: 1.5rem;
    }
    .error {
      gap: 1rem;
      border: 1px solid var(--border);
      border-radius: 0.5rem;
      background: color-mix(in oklab, var(--foreground) 3%, var(--background));
      box-shadow: 0 12px 32px -12px rgb(0 0 0 / 0.25);
      -webkit-app-region: no-drag;
    }
    .heading { display: grid; gap: 0.25rem; }
    .error-title {
      margin: 0;
      color: var(--foreground);
      font-size: var(--text-title);
      font-weight: 600;
      line-height: 1.5rem;
      letter-spacing: -0.025em;
    }
    .status, .note p {
      margin: 0;
      color: var(--muted-foreground);
      font-size: var(--text-ui);
      line-height: 1.625;
    }
    .note { display: grid; gap: 0.25rem; }
    .path {
      margin: 0;
      color: var(--muted-foreground);
      font-family: var(--font-mono);
      font-size: 0.75rem;
      overflow-wrap: anywhere;
      user-select: text;
    }
    .actions {
      display: flex;
      flex-wrap: wrap;
      justify-content: flex-end;
      gap: 0.5rem;
    }
    .actions .ghost { margin-right: auto; }
    button {
      min-height: 2rem;
      border: 1px solid transparent;
      border-radius: var(--radius);
      padding: 0.375rem 0.875rem;
      background: transparent;
      color: var(--foreground);
      font: inherit;
      font-size: var(--text-ui);
      font-weight: 500;
      cursor: pointer;
    }
    button.primary {
      background: var(--primary);
      color: var(--background);
      font-weight: 600;
    }
    button.primary:hover { filter: brightness(1.08); }
    button.outline { border-color: var(--border); }
    button.outline:hover, button.ghost:hover {
      background: color-mix(in oklab, var(--foreground) 7%, transparent);
    }
    button.ghost { color: var(--muted-foreground); }
    button:focus-visible { outline: 2px solid var(--primary); outline-offset: 2px; }
    button:disabled { opacity: 0.6; cursor: default; }
    details {
      min-width: 0;
      color: var(--muted-foreground);
      font-size: var(--text-ui);
    }
    summary {
      width: fit-content;
      list-style: none;
      cursor: pointer;
    }
    summary::-webkit-details-marker { display: none; }
    summary::before {
      content: "";
      display: inline-block;
      width: 0.375rem;
      height: 0.375rem;
      margin: 0 0.5rem 0.1rem 0.125rem;
      border-right: 1.5px solid currentColor;
      border-bottom: 1.5px solid currentColor;
      transform: rotate(-45deg);
      transition: transform 120ms ease;
    }
    details[open] summary::before { transform: rotate(45deg); }
    summary:hover { color: var(--foreground); }
    details .path { margin-top: 0.5rem; }
    pre {
      max-height: 15rem;
      margin: 0.5rem 0 0;
      overflow: auto;
      user-select: text;
      white-space: pre-wrap;
      overflow-wrap: anywhere;
      border-radius: var(--radius);
      padding: 0.625rem 0.75rem;
      background: color-mix(in oklab, var(--foreground) 6%, var(--background));
      color: var(--foreground);
      font-family: var(--font-mono);
      font-size: 0.75rem;
      line-height: 1.5;
    }
    /* Standard scrollbar-width/color would disable these in Chromium. */
    pre::-webkit-scrollbar { width: 0.5rem; height: 0.5rem; }
    pre::-webkit-scrollbar-button { display: none; }
    pre::-webkit-scrollbar-track { background: transparent; }
    pre::-webkit-scrollbar-thumb {
      border: 2px solid transparent;
      border-radius: 999px;
      background: color-mix(in oklab, var(--foreground) 25%, transparent) padding-box;
    }
    ${STARTUP_SPLASH_STYLES}
  `;
}
