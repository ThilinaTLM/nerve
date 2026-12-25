import type { IncomingMessage } from "node:http";
import type { Duplex } from "node:stream";
import { createMessageFactory, ProtocolConnection } from "@nervekit/protocol";
import { ProtocolServerSession } from "@nervekit/protocol/server";
import {
  websocketTransport,
  type WebSocketLike,
} from "@nervekit/protocol/adapters";
import { isWorkbenchOperation } from "@nervekit/contracts/events";
import { WorkbenchConnection } from "./workbench-connection.js";
import { createConversationProtocolSession } from "./conversation-channel.js";
import {
  STREAM_SUBSCRIPTION_CAPABILITY,
  type ProtocolV1Message,
} from "@nervekit/contracts/wire";
import type WebSocket from "ws";
import type { WebSocketServer } from "ws";
import type { ServerAdapterContexts } from "../contexts.js";

type ProtocolWebSocketContext = ServerAdapterContexts["websocket"];
import { allOperationDefinitions } from "@nervekit/contracts/operations";
const WORKBENCH_CAPABILITIES = [
  "encoding.json",
  "event.notify",
  STREAM_SUBSCRIPTION_CAPABILITY,
  ...allOperationDefinitions()
    .filter((definition) => isWorkbenchOperation(definition.method))
    .map((definition) => definition.requiredCapability)
    .filter((capability): capability is string => Boolean(capability)),
];
import type { Principal } from "../../domains/access/access-gate.js";
import type { AccessService } from "../../domains/access/access-service.js";
import { gateRequestFromUpgrade } from "../http/gate-request.js";
import {
  isRequestHostAllowed,
  type HostAllowlist,
} from "../http/host-allowlist.js";
import { PROTOCOL_HEARTBEAT, PROTOCOL_SESSION_LIMITS } from "./constants.js";
import { workbenchWebSocketRpcDispatcher } from "./http-dispatcher.js";
import { orchestratorSource } from "./messages.js";

export interface LocalProtocolSession {
  readonly closed: Promise<void>;
  dispose(): void;
  shutdown(message?: string): Promise<void>;
}

const UPGRADE_REJECTION: Record<number, string> = {
  401: "Unauthorized",
  403: "Forbidden",
  429: "Too Many Requests",
};

const activeSessionCounts = new WeakMap<ProtocolWebSocketContext, number>();

function updateActiveSessions(
  state: ProtocolWebSocketContext,
  delta: number,
): void {
  if (!state.performanceDiagnostics.enabled) return;
  const count = Math.max(0, (activeSessionCounts.get(state) ?? 0) + delta);
  activeSessionCounts.set(state, count);
  state.performanceDiagnostics.gauge("websocket.sessions", count);
}

export interface ProtocolSocketServer {
  on(
    event: "upgrade",
    listener: (request: IncomingMessage, socket: Duplex, head: Buffer) => void,
  ): unknown;
}

export function installProtocolWebSocketUpgrade(
  server: ProtocolSocketServer,
  webSockets: WebSocketServer,
  state: ProtocolWebSocketContext,
  access: AccessService,
  isAllowedHost: HostAllowlist,
): Set<LocalProtocolSession> {
  const sessions = new Set<LocalProtocolSession>();
  server.on("upgrade", (request, socket, head) => {
    // Node drops its own listener on upgrade: a reset while authenticating
    // would otherwise end the process.
    socket.on("error", () => socket.destroy());
    const refuseHost = () => {
      socket.write("HTTP/1.1 421 Misdirected Request\r\n\r\n");
      socket.destroy();
    };
    // Nothing catches a throw from this listener, and both the request target
    // and the Host header can be unparsable.
    let url: URL;
    let gateRequest: ReturnType<typeof gateRequestFromUpgrade>;
    try {
      url = new URL(request.url ?? "/", `http://${state.host}:${state.port}`);
      if (
        url.pathname !== "/ws/workbench" &&
        url.pathname !== "/ws/conversations"
      ) {
        socket.destroy();
        return;
      }
      gateRequest = gateRequestFromUpgrade(request);
    } catch {
      refuseHost();
      return;
    }
    if (
      !isRequestHostAllowed(
        isAllowedHost,
        access.gate.resolveClient(gateRequest),
        access.tunnelHost,
      )
    ) {
      refuseHost();
      return;
    }
    void access.gate
      .authenticate(gateRequest, { websocket: true })
      .then((outcome) => {
        if (!outcome.ok || !outcome.principal) {
          const status = outcome.ok ? 401 : outcome.status;
          const retry =
            !outcome.ok && outcome.retryAfterSeconds !== undefined
              ? `Retry-After: ${outcome.retryAfterSeconds}\r\n`
              : "";
          socket.write(
            `HTTP/1.1 ${status} ${UPGRADE_REJECTION[status] ?? "Unauthorized"}\r\n${retry}Connection: close\r\nContent-Length: 0\r\n\r\n`,
          );
          socket.destroy();
          return;
        }
        upgrade(outcome.principal);
      })
      .catch(() => {
        socket.write("HTTP/1.1 500 Internal Server Error\r\n\r\n");
        socket.destroy();
      });

    const upgrade = (principal: Principal) => {
      webSockets.handleUpgrade(request, socket, head, (ws) => {
        const createSession =
          url.pathname === "/ws/conversations"
            ? createConversationProtocolSession
            : createLocalProtocolSession;
        const binding = createSession(ws, state, () =>
          sessions.delete(binding),
        );
        sessions.add(binding);
        const untrack = access.sockets.track(principal, ws);
        ws.on("close", () => {
          untrack();
          binding.dispose();
        });
        ws.on("error", binding.dispose);
      });
    };
  });
  return sessions;
}

export function createLocalProtocolSession(
  ws: WebSocket,
  state: ProtocolWebSocketContext,
  onDispose: () => void = () => undefined,
): LocalProtocolSession {
  const workbenchConnection = new WorkbenchConnection();
  const monitorOwner = `monitor_${crypto.randomUUID()}`;
  const diagnostics = state.performanceDiagnostics.enabled
    ? state.performanceDiagnostics
    : undefined;
  diagnostics?.count("websocket.sessionOpened");
  updateActiveSessions(state, 1);
  const peer = orchestratorSource(state.daemonId);
  const messages = createMessageFactory({
    source: peer,
    target: { role: "ui" },
  });
  const transport = websocketTransport(ws as unknown as WebSocketLike);
  let unsubscribeNotify: () => void = () => undefined;

  let resolveClosed: () => void = () => undefined;
  const closed = new Promise<void>((resolve) => {
    resolveClosed = resolve;
  });
  let disposed = false;
  const dispose = () => {
    if (disposed) return;
    disposed = true;
    diagnostics?.count("websocket.sessionClosed");
    updateActiveSessions(state, -1);
    try {
      unsubscribeNotify();
      state.operationContexts.platform.push.releaseOwner(monitorOwner);
      state.operationContexts.git.prSync.releaseOwner(monitorOwner);
      state.operationContexts.git.workspaceSync.releaseOwner(monitorOwner);
      session.dispose();
      connection.dispose();
      void state.operationContexts.platform.workspaceMonitor
        .releaseOwner(monitorOwner)
        .catch((error: unknown) =>
          state.logger.warn("Could not release monitor session", {
            error: boundedError(error),
          }),
        );
      onDispose();
    } finally {
      resolveClosed();
    }
  };
  const closeProtocolError = async () => {
    if (disposed) return;
    unsubscribeNotify();
    try {
      await session.shutdown("protocol_error", "Invalid protocol frame");
      connection.dispose();
      await transport.close(1002, "protocol_error");
    } finally {
      dispose();
    }
  };

  const session: ProtocolServerSession = new ProtocolServerSession({
    acceptingPeer: peer,
    allowedPeerRoles: ["ui"],
    createMessage: messages,
    capabilities: WORKBENCH_CAPABILITIES,
    limits: PROTOCOL_SESSION_LIMITS,
    onMessageTooLarge: (message) =>
      state.logger
        .warn(`Oversized ${message.kind} skipped or resync required`)
        .catch(() => undefined),
    heartbeat: PROTOCOL_HEARTBEAT,
    sessionId: () => `ses_${crypto.randomUUID()}`,
    send: async (message): Promise<void> => {
      await connection.send(message as ProtocolV1Message);
    },
    close: async (code, reason) => transport.close(code, reason),
    rpcDispatcher: ({ capabilities }) =>
      workbenchWebSocketRpcDispatcher(state, capabilities, monitorOwner),
    subscriptions: {
      async resolve() {
        return { accepted: true, streams: [] };
      },
    },
  });
  const connection = new ProtocolConnection({
    transport,
    limits: PROTOCOL_SESSION_LIMITS,
    onMessage: async (message): Promise<void> => {
      workbenchConnection?.receive(message);
      await session.receive(message);
    },
    onProtocolError: () => {
      closeProtocolError().catch((error: unknown) => {
        void state.logger
          .warn("Protocol WebSocket close failed", {
            error: boundedError(error),
          })
          .catch(() => undefined);
        dispose();
      });
    },
    onError: (error) => {
      void state.logger
        .warn("Protocol WebSocket session failed", {
          error: boundedError(error),
        })
        .catch(() => undefined);
      dispose();
    },
  });
  unsubscribeNotify = state.events.subscribeNotify((event) => {
    if (!workbenchConnection.accepts(event)) return;
    diagnostics?.count("websocket.notifyDelivery");
    void session.notify(event).catch((error: unknown) => {
      if (disposed) return;
      void state.logger
        .warn("Protocol notify publication failed", {
          error: boundedError(error),
        })
        .catch(() => undefined);
      dispose();
    });
  });

  return {
    closed,
    dispose,
    async shutdown(message = "Daemon shutting down") {
      if (disposed) return;
      unsubscribeNotify();
      state.operationContexts.platform.push.releaseOwner(monitorOwner);
      state.operationContexts.git.prSync.releaseOwner(monitorOwner);
      state.operationContexts.git.workspaceSync.releaseOwner(monitorOwner);
      let failure: unknown;
      try {
        await session.shutdown("server_shutdown", message);
      } catch (error) {
        if (ws.readyState < 2) failure = error;
      }
      try {
        await connection.close(1001, message);
      } catch (error) {
        if (ws.readyState < 2 && failure === undefined) failure = error;
      } finally {
        dispose();
      }
      if (failure !== undefined) throw failure;
    },
  };
}

function boundedError(error: unknown): string {
  return (error instanceof Error ? error.message : String(error)).slice(0, 512);
}
