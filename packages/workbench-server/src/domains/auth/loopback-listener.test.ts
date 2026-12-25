import assert from "node:assert/strict";
import { connect } from "node:net";
import { describe, it } from "node:test";
import { listenForLoopbackRedirect } from "./loopback-listener.js";

void describe("loopback redirect listener", () => {
  void it("answers 404 to an unparsable target and keeps listening", async () => {
    const listener = await listenForLoopbackRedirect({});
    const { port } = new URL(listener.redirectUri);
    try {
      const socket = connect(Number(port), "127.0.0.1");
      socket.write(
        "GET //[ HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
      );
      let reply = "";
      for await (const chunk of socket) reply += String(chunk);
      assert.match(reply, /^HTTP\/1\.1 404 /);
    } finally {
      listener.close();
    }
  });
});
