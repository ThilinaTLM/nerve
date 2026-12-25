import assert from "node:assert/strict";
import { createServer } from "node:http";
import { connect, type AddressInfo } from "node:net";
import { describe, it } from "node:test";
import type { WebSocketServer } from "ws";
import type { AccessService } from "../../domains/access/access-service.js";
import { installProtocolWebSocketUpgrade } from "./protocol-websocket.js";

async function upgradeReply(
  port: number,
  target: string,
  host: string,
): Promise<string> {
  const socket = connect(port, "127.0.0.1");
  socket.write(
    `GET ${target} HTTP/1.1\r\nHost: ${host}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n`,
  );
  let reply = "";
  for await (const chunk of socket) reply += String(chunk);
  return reply;
}

void describe("protocol WebSocket upgrade", () => {
  void it("refuses an unparsable Host or target instead of throwing", async () => {
    const server = createServer();
    installProtocolWebSocketUpgrade(
      server,
      {} as WebSocketServer,
      { host: "127.0.0.1", port: 0 } as Parameters<
        typeof installProtocolWebSocketUpgrade
      >[2],
      {} as AccessService,
      () => true,
    );
    await new Promise<void>((resolve) =>
      server.listen(0, "127.0.0.1", resolve),
    );
    const { port } = server.address() as AddressInfo;
    try {
      for (const [target, host] of [
        ["/ws/workbench", "a b"],
        ["/ws/workbench", "localhost, evil.com"],
        ["/ws/conversations", "[::1]x"],
        ["//[", "localhost"],
      ] as const)
        assert.match(
          await upgradeReply(port, target, host),
          /^HTTP\/1\.1 421 /,
        );
    } finally {
      server.close();
    }
  });
});
