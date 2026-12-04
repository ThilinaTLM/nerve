import type { Hono } from "hono";
import type { ServerAdapterContexts } from "../../contexts.js";
import { createConversationAssetRoutes } from "./conversation-asset-routes.js";
import { createAuthRoutes } from "./auth-routes.js";
import { createExtensionFrameRoutes } from "./extension-frame-routes.js";
import { createHtmlPreviewRoutes } from "./html-preview-routes.js";
import { createFilesystemContentRoutes } from "./filesystem-content-routes.js";
import { createLogRoutes } from "./log-routes.js";
import { createProjectAssetRoutes } from "./project-asset-routes.js";
import { createProtocolRoutes } from "./protocol-routes.js";
import { createSettingsRoutes } from "./settings-routes.js";
import { createStatusRoutes } from "./status-routes.js";
import { createLaunchLogRoutes } from "./launch-log-routes.js";
import { createUpgradeReportRoutes } from "./upgrade-report-routes.js";
import { createTranscriptionRoutes } from "./transcription-routes.js";
import { createSpeechRoutes } from "./speech-routes.js";

export interface ApiRoutesState {
  readonly adapterContexts: ServerAdapterContexts;
  readonly applicationLogsEnabled: boolean;
}

export function mountApiRoutes(app: Hono, state: ApiRoutesState): void {
  const contexts = state.adapterContexts.http;
  app.route(
    "/api/assets",
    createConversationAssetRoutes(contexts.conversationAssets),
  );
  app.route("/api", createStatusRoutes(contexts.status));
  app.route("/api", createSettingsRoutes(contexts.settings));
  app.route("/api", createUpgradeReportRoutes(contexts.upgradeReports));
  app.route("/api", createAuthRoutes(contexts.auth));
  app.route("/api", createProtocolRoutes(contexts.protocol));
  app.route("/api", createTranscriptionRoutes(contexts.transcription));
  app.route("/api", createSpeechRoutes(contexts.speech));
  if (state.applicationLogsEnabled) {
    app.route("/api", createLogRoutes(contexts.logs));
  } else {
    app.all("/api/logs", (c) => c.notFound());
    app.all("/api/logs/*", (c) => c.notFound());
  }
  app.route("/api", createLaunchLogRoutes(contexts.launchLogs));
  app.route("/api", createFilesystemContentRoutes(contexts.filesystem));
  app.route(
    "/",
    createHtmlPreviewRoutes(
      (id) => contexts.filesystem.getProject(id).directory,
    ),
  );
  app.route("/", createExtensionFrameRoutes(contexts.extensionFrames));
  app.route("/api/projects", createProjectAssetRoutes(contexts.projectAssets));
}
