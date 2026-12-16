import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  DAEMON_LEASE_CONFLICT_CODE,
  STORAGE_HOME_LOCKED_CODE,
} from "@nervekit/contracts/storage";
import { startupErrorRetryable } from "../src/window/loading-pages.js";
import { ensureDaemonConnection } from "../src/daemon/connection.ts";
import { DaemonAccessError } from "../src/daemon/ports.ts";
import { fakeDaemonWorld, healthyDaemon } from "./support/fake-daemon-ports.ts";

describe("daemon connection service", () => {
  it("redeems a pairing code for a device credential and stores it per origin", async () => {
    const world = fakeDaemonWorld();
    const daemon = await ensureDaemonConnection(
      {
        mode: "remote",
        remoteUrl: "https://nerve.example.com:8443/path",
        pairCode: "ABCD-EFGH",
      },
      world.ports,
    );
    assert.equal(daemon.mode, "remote");
    assert.equal(daemon.owned, false);
    assert.equal(daemon.url, "https://nerve.example.com:8443");
    assert.equal(daemon.token, "nd_dev_1.secret");
    assert.deepEqual(world.accessCalls, [
      {
        kind: "redeemPairingCode",
        url: "https://nerve.example.com:8443",
        code: "ABCD-EFGH",
        deviceName: "Nerve Desktop (test)",
      },
    ]);
    assert.equal(
      world.storedCredentials.get("https://nerve.example.com:8443"),
      "nd_dev_1.secret",
    );
    assert.equal(world.launches.length, 0, "remote mode never launches");
    await daemon.stop();
  });

  it("reuses the stored credential and ignores a spent pairing code", async () => {
    const world = fakeDaemonWorld();
    world.storedCredentials.set("http://10.0.0.5:3747", "nd_old.secret");
    const daemon = await ensureDaemonConnection(
      { remoteUrl: "http://10.0.0.5:3747", pairCode: "ABCD-EFGH" },
      world.ports,
    );
    assert.equal(daemon.token, "nd_old.secret");
    assert.equal(world.accessCalls.length, 0);
    await daemon.stop();
  });

  it("drops a rejected stored credential and pairs again", async () => {
    const world = fakeDaemonWorld();
    world.storedCredentials.set("http://10.0.0.5:3747", "nd_revoked.secret");
    world.healthResults.rejectedTokens.add("nd_revoked.secret");
    const daemon = await ensureDaemonConnection(
      { remoteUrl: "http://10.0.0.5:3747", pairCode: "ABCD-EFGH" },
      world.ports,
    );
    assert.equal(daemon.token, "nd_dev_1.secret");
    assert.equal(
      world.storedCredentials.get("http://10.0.0.5:3747"),
      "nd_dev_1.secret",
    );
    await daemon.stop();
  });

  it("explains how to pair when no credential is available", async () => {
    const world = fakeDaemonWorld();
    await assert.rejects(
      ensureDaemonConnection(
        { remoteUrl: "http://10.0.0.5:3747" },
        world.ports,
      ),
      /--pair-code/,
    );
  });

  it("surfaces pairing failures with the server's message", async () => {
    const world = fakeDaemonWorld();
    world.access.failWith = new DaemonAccessError(
      400,
      "PAIRING_CODE_INVALID",
      "Pairing code is invalid or expired.",
    );
    await assert.rejects(
      ensureDaemonConnection(
        { remoteUrl: "https://nerve.example.com", pairCode: "ABCD-EFGH" },
        world.ports,
      ),
      /Could not pair.*invalid or expired/,
    );
    assert.equal(world.storedCredentials.size, 0);
  });

  it("fails when the remote daemon is unreachable after pairing", async () => {
    const world = fakeDaemonWorld();
    world.healthResults.value = false;
    await assert.rejects(
      ensureDaemonConnection(
        { remoteUrl: "http://10.0.0.5:3747", pairCode: "ABCD-EFGH" },
        world.ports,
      ),
      /Could not connect to remote Nerve daemon/,
    );
    assert.equal(world.storedCredentials.size, 0);
  });

  it("treats --token as a deprecated bootstrap for a device credential", async () => {
    const world = fakeDaemonWorld();
    const daemon = await ensureDaemonConnection(
      { remoteUrl: "https://nerve.example.com", token: "tok_remote" },
      world.ports,
    );
    assert.equal(daemon.token, "nd_dev_1.secret");
    assert.equal(world.accessCalls[0]?.kind, "createPairingCode");
    assert.equal(
      (world.accessCalls[0] as { bearer: string }).bearer,
      "tok_remote",
    );
    assert.ok(
      world.logs.some(
        (entry) => entry.level === "warn" && /deprecated/.test(entry.message),
      ),
    );
    assert.equal(
      world.storedCredentials.get("https://nerve.example.com"),
      "nd_dev_1.secret",
    );
    await daemon.stop();
  });

  it("falls back to the legacy token without storing it when bootstrap is refused", async () => {
    const world = fakeDaemonWorld({ env: { NERVE_DAEMON_TOKEN: "tok_env" } });
    world.access.failWith = new DaemonAccessError(403, "FORBIDDEN", "no");
    const daemon = await ensureDaemonConnection(
      { remoteUrl: "https://nerve.example.com" },
      world.ports,
    );
    assert.equal(daemon.token, "tok_env");
    assert.equal(world.storedCredentials.size, 0);
    await daemon.stop();
  });

  it("adopts an existing healthy local daemon in monitor-only mode", async () => {
    const world = fakeDaemonWorld({
      env: { NERVE_HOME: "/data/nerve" },
      discovery: [healthyDaemon()],
    });
    const daemon = await ensureDaemonConnection({}, world.ports);
    assert.equal(daemon.mode, "local");
    assert.equal(daemon.owned, false);
    assert.equal(daemon.url, "http://127.0.0.1:3747");
    assert.equal(world.launches.length, 0, "existing daemons are not spawned");
    assert.equal(world.discoveryCalls[0]?.home, "/data/nerve");
    await daemon.stop();
  });

  it("rejects an existing local daemon from a different desktop version", async () => {
    const world = fakeDaemonWorld({
      bundledDaemonVersion: "0.32.0",
      discovery: [healthyDaemon({ version: "0.31.1" })],
    });
    await assert.rejects(
      ensureDaemonConnection({}, world.ports),
      /daemon from version 0\.31\.1.*requires version 0\.32\.0.*Quit the existing Nerve process/,
    );
    assert.equal(world.launches.length, 0);
  });

  it("rejects an existing loopback daemon when LAN access is requested", async () => {
    const world = fakeDaemonWorld({
      discovery: [healthyDaemon({ host: "127.0.0.1" })],
    });
    await assert.rejects(
      ensureDaemonConnection({ allowRemote: true }, world.ports),
      /cannot accept LAN clients/,
    );
  });

  it("rejects an existing daemon without mobile HTTPS when requested", async () => {
    const world = fakeDaemonWorld({
      discovery: [healthyDaemon()],
    });
    await assert.rejects(
      ensureDaemonConnection({ mobileHttps: true }, world.ports),
      /mobile HTTPS is not enabled/,
    );
  });

  it("fails clearly when the workbench server build is missing", async () => {
    const world = fakeDaemonWorld({
      discovery: [undefined],
      serverMainExists: false,
    });
    await assert.rejects(
      ensureDaemonConnection({}, world.ports),
      /workbench server build was not found/,
    );
    assert.equal(world.launches.length, 0);
  });

  it("raises low owned-daemon heap overrides before launch", async () => {
    const world = fakeDaemonWorld({
      env: { NERVE_DAEMON_MAX_OLD_SPACE_MB: "128" },
      discovery: [undefined, healthyDaemon()],
    });
    const daemon = await ensureDaemonConnection({}, world.ports);
    assert.equal(
      world.launches[0]?.env.NODE_OPTIONS,
      "--max-old-space-size=512",
    );
    assert.ok(
      world.logs.some(
        (entry) =>
          entry.level === "warn" && entry.message.includes("supported minimum"),
      ),
    );
    await daemon.stop();
  });

  it("adopts a daemon that wins the discovery-to-launch race", async () => {
    const world = fakeDaemonWorld({
      discovery: [undefined, undefined, healthyDaemon()],
    });
    const startup = ensureDaemonConnection({}, world.ports);
    await new Promise((resolve) => setImmediate(resolve));
    world.children[0]?.emitOutput(
      "stderr",
      `[${DAEMON_LEASE_CONFLICT_CODE}] another daemon owns daemon.json\n`,
    );
    world.children[0]?.exit(1);
    await world.scheduler.advance(200);

    const daemon = await startup;
    assert.equal(daemon.owned, false);
    assert.equal(world.launches.length, 1);
    assert.equal(world.crashReports.length, 0);
    assert.ok(
      world.logs.some((entry) => entry.message.includes("Adopted competing")),
    );
    await daemon.stop();
  });

  it("reapplies version checks to a daemon adopted after a lease race", async () => {
    const world = fakeDaemonWorld({
      discovery: [undefined, undefined, healthyDaemon({ version: "0.31.1" })],
    });
    const startup = ensureDaemonConnection({}, world.ports);
    await new Promise((resolve) => setImmediate(resolve));
    world.children[0]?.emitOutput(
      "stderr",
      `[${DAEMON_LEASE_CONFLICT_CODE}] another daemon owns daemon.json\n`,
    );
    world.children[0]?.exit(1);
    const rejected = assert.rejects(
      startup,
      /daemon from version 0\.31\.1.*requires version 0\.32\.0/,
    );
    await world.scheduler.advance(200);
    await rejected;
  });

  it("fails retryably when the process holding the home never becomes healthy", async () => {
    const world = fakeDaemonWorld({ discovery: [undefined] });
    const startup = ensureDaemonConnection(
      { startupTimeoutMs: 1_000 },
      world.ports,
    );
    await new Promise((resolve) => setImmediate(resolve));
    world.children[0]?.emitOutput(
      "stderr",
      `StorageHomeLockedError: A live Nerve daemon (4289) is using this home. { code: '${STORAGE_HOME_LOCKED_CODE}' }\n`,
    );
    world.children[0]?.exit(1);
    const rejected = assert.rejects(startup, (error) => {
      assert.match(String(error), /did not become ready within/);
      assert.equal(startupErrorRetryable(error), true);
      return true;
    });
    await world.scheduler.advance(1_000);
    await rejected;
    assert.equal(world.crashReports.length, 0);
  });

  it("launches an owned daemon when no existing daemon is found", async () => {
    const world = fakeDaemonWorld({
      env: { NERVE_HOST: "127.0.0.1" },
      discovery: [undefined, healthyDaemon()],
    });
    const daemon = await ensureDaemonConnection({ port: 4000 }, world.ports);
    assert.equal(daemon.owned, true);
    assert.equal(daemon.mode, "local");
    assert.equal(world.launches.length, 1);
    assert.equal(world.launches[0]?.serverMain, "/opt/nerve/server/main.js");
    assert.equal(world.launches[0]?.env.NERVE_PORT, undefined);
    assert.deepEqual(world.launches[0]?.args, ["--port", "4000"]);
    assert.equal(world.launches[0]?.env.ELECTRON_RUN_AS_NODE, "1");
    assert.equal(daemon.url, "http://127.0.0.1:3747");
    await daemon.stop();
  });
});
