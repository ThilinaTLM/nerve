import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { HomeAdmissionError } from "@nervekit/contracts/settings";
import { DaemonStartupError } from "../src/daemon/diagnostics.js";
import {
  errorHtml,
  loadingHtml,
  startupErrorRetryable,
} from "../src/window/loading-pages.js";

describe("loadingHtml", () => {
  it("renders the shared splash hooks and escapes the status text", () => {
    const html = loadingHtml({ status: `Waiting for "local" <daemon>` });
    assert.match(html, /id="startup-splash"/);
    assert.match(html, /id="startup-splash-status"/);
    assert.match(html, /id="startup-splash-fill"/);
    assert.match(html, /Waiting for &quot;local&quot; &lt;daemon&gt;/);
    assert.doesNotMatch(html, /<daemon>/);
  });

  it("shows the escaped version in the splash footer", () => {
    assert.match(
      loadingHtml({ version: "0.41.0<beta>" }),
      /<p id="startup-splash-version">Nerve 0\.41\.0&lt;beta&gt;<\/p>/,
    );
    assert.match(loadingHtml(), /<p id="startup-splash-version"><\/p>/);
  });
});

describe("errorHtml", () => {
  it("renders concise retry guidance with escaped collapsed diagnostics", () => {
    const html = errorHtml(
      new Error(`failed <script>alert("x")</script>`),
      "/tmp/<nerve>",
      { retry: true },
    );
    assert.match(html, /Nerve is unavailable/);
    assert.match(html, /Try again/);
    assert.match(html, /Technical details/);
    assert.match(html, /retryStartup/);
    assert.match(html, /failed &lt;script&gt;/);
    assert.match(html, /\/tmp\/&lt;nerve&gt;\/logs/);
    assert.doesNotMatch(html, /failed <script>/);
    assert.doesNotMatch(html, /Restart Daemon/);
  });

  it("omits retry when unavailable but keeps the copy and quit escapes", () => {
    const html = errorHtml(new Error("offline"));
    assert.doesNotMatch(html, /startup-retry/);
    assert.match(html, /Copy diagnostics/);
    assert.match(html, /Quit Nerve/);
  });

  it("explains a home owned by another process and offers retry", () => {
    const error = new DaemonStartupError(
      "Nerve daemon exited before it became ready with code 1.",
      "[stderr] StorageHomeLockedError: A live Nerve daemon (4289) is using this home. { code: 'STORAGE_HOME_LOCKED' }",
    );
    assert.equal(startupErrorRetryable(error), true);
    const html = errorHtml(error, "/home/me/.nerve", {
      retry: true,
      title: "Nerve couldn't start",
    });
    assert.match(html, /Nerve is already running/);
    assert.match(html, /id="startup-retry"/);
  });

  it("renders only safe structured migration failure details", () => {
    const html = errorHtml({
      failure: {
        code: "MIGRATION_STEP_FAILED",
        phase: "apply",
        message: "Storage migration failed.",
        retryable: false,
        stepId: "0010-example",
        cause: "token=secret",
        path: "/private/data/record.json",
      },
    });
    assert.match(html, /MIGRATION_STEP_FAILED/);
    assert.match(html, /0010-example/);
    assert.doesNotMatch(html, /token=secret/);
    assert.doesNotMatch(html, /private\/data/);
    assert.doesNotMatch(html, /startup-retry/);
  });

  it("offers retry for retryable structured migration failures", () => {
    const html = errorHtml({
      failure: {
        code: "MIGRATION_HOME_LOCKED",
        phase: "lock",
        message: "Storage is temporarily locked.",
        retryable: true,
      },
    });
    assert.match(html, /startup-retry/);
  });
});

for (const kind of [
  "too_old",
  "manifest_invalid",
  "ledger_unexpected",
  "layout_unrecognized",
] as const) {
  it(`renders instructions without recovery or retry for ${kind} across child-process boundaries`, () => {
    const error = new Error(
      new HomeAdmissionError(kind, "preserve <data>").message,
    );
    const html = errorHtml(error, "/tmp/<home>", { retry: true });
    assert.equal(startupErrorRetryable(error), false);
    assert.match(html, /Home folder: \/tmp\/&lt;home&gt;/);
    assert.match(
      html,
      /Close Nerve, delete or move this folder, then reopen Nerve to start with an empty home\./,
    );
    assert.doesNotMatch(
      html,
      /id="startup-retry"|startFresh|start-fresh|keep providers|archive|upgradeInstructions/,
    );
    assert.equal(
      html.includes(
        "To keep your conversation history, run Nerve 0.34.1 once, then reopen this version.",
      ),
      kind === "too_old",
    );
    assert.equal(html.includes("Open folder"), kind !== "too_old");
    assert.match(html, /preserve &lt;data&gt;/);
    assert.doesNotMatch(html, /<home>|preserve <data>/);
  });
}

it("does not retry unclassified failures", () => {
  assert.equal(startupErrorRetryable(new Error("unknown failure")), false);
});
