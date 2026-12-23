import assert from "node:assert/strict";
import { removeTree } from "@nervekit/test-kit";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, describe, it } from "node:test";
import { DEVICE_ABSOLUTE_LIFETIME_MS } from "@nervekit/contracts/access";
import { Hono } from "hono";
import { createApiAuthMiddleware } from "../../../src/adapters/http/auth-middleware.js";
import { webClientCors } from "../../../src/adapters/http/web-client-cors.js";
import { createAccessRoutes } from "../../../src/adapters/http/routes/access-routes.js";
import {
  AccessService,
  type AccessSettings,
} from "../../../src/domains/access/access-service.js";
import { storagePaths } from "../../../src/infrastructure/storage-bootstrap/index.js";
import { EventEmitter } from "node:events";
import type { Server, Socket } from "node:net";
import { markTunnelListener } from "../../../src/infrastructure/network/tunnel-sockets.js";
import { withPeer } from "../../support/peer-address.js";

const roots: string[] = [];
after(() => Promise.all(roots.map((r) => removeTree(r))));

const TOKEN = "nt_test-local-token";
const json = { "content-type": "application/json" };
const local = { authorization: `Bearer ${TOKEN}` };

async function fixture(settings: AccessSettings = {}) {
  const home = await mkdtemp(join(tmpdir(), "nerve-access-"));
  roots.push(home);
  const paths = storagePaths(home);
  const access = new AccessService({ paths, localToken: TOKEN, settings });
  const app = new Hono();
  app.use("/api/*", createApiAuthMiddleware(access.gate));
  app.route("/api/access", createAccessRoutes(access));
  app.get("/api/ping", (c) => c.json({ ok: true }));
  const from = (address: string) => {
    const peerApp = withPeer(app, address);
    return peerApp;
  };
  return { access, paths, app, from };
}

/** A request over HTTPS from a LAN client, as through a TLS listener. */
const SECURE = "https://192.168.1.5:3748";

async function pairCode(app: Hono, purpose = "mobile") {
  const response = await withPeer(app).request("/api/access/pairing-codes", {
    method: "POST",
    headers: { ...local, ...json },
    body: JSON.stringify({ purpose }),
  });
  assert.equal(response.status, 200);
  return (await response.json()) as { code: string; expiresAt: number };
}

describe("access routes", () => {
  it("pairs a phone over TLS with a cookie, lists it, and revokes it", async () => {
    const { app, access } = await fixture();
    const { code } = await pairCode(app);
    const peer = withPeer(app, "192.168.1.20");
    const redeem = await peer.request(`${SECURE}/api/access/pair`, {
      method: "POST",
      headers: { ...json, host: "192.168.1.5:3748" },
      body: JSON.stringify({ code, deviceName: "Pixel 8", kind: "mobile" }),
    });
    assert.equal(redeem.status, 200);
    const grant = (await redeem.json()) as {
      device: { id: string };
      credential?: string;
    };
    assert.equal(grant.credential, undefined, "browsers never see the secret");
    const setCookie = redeem.headers.get("set-cookie") ?? "";
    assert.match(setCookie, /^__Host-nerve_session=nd_dev_/);
    assert.match(setCookie, /HttpOnly; Secure|Secure; HttpOnly|; Secure/);
    assert.match(setCookie, /SameSite=Strict/);
    const cookie = setCookie.split(";")[0]!;

    const ping = await peer.request(`${SECURE}/api/ping`, {
      headers: { cookie },
    });
    assert.equal(ping.status, 200);

    // The code was single use.
    const again = await peer.request(`${SECURE}/api/access/pair`, {
      method: "POST",
      headers: json,
      body: JSON.stringify({ code, deviceName: "Other", kind: "mobile" }),
    });
    assert.equal(again.status, 400);
    assert.equal(
      ((await again.json()) as { error: { code: string } }).error.code,
      "PAIRING_CODE_INVALID",
    );

    // The paired device can mint codes, list devices and sees itself as current.
    const devices = await peer.request(`${SECURE}/api/access/devices`, {
      headers: { cookie },
    });
    const listed = (await devices.json()) as {
      devices: Array<{ id: string; current: boolean; name: string }>;
    };
    assert.deepEqual(
      listed.devices.map((d) => [d.name, d.current]),
      [["Pixel 8", true]],
    );

    // Revocation closes live sockets and invalidates the credential.
    const closed: number[] = [];
    access.sockets.track(
      { kind: "device", deviceId: grant.device.id },
      { close: (c) => void closed.push(c ?? 0) },
    );
    const revoke = await withPeer(app).request(
      `/api/access/devices/${grant.device.id}`,
      { method: "DELETE", headers: local },
    );
    assert.equal(revoke.status, 200);
    assert.deepEqual(closed, [4401]);
    assert.equal(
      (await peer.request(`${SECURE}/api/ping`, { headers: { cookie } }))
        .status,
      401,
    );

    const events = (await access.audit.recent(10)).map((e) => e.type);
    assert.ok(events.includes("pair") && events.includes("revoked"));
    assert.ok(
      !JSON.stringify(await access.audit.recent(50)).includes("nd_dev_"),
    );
  });

  it("gives bearer clients the credential, rotates it, and refuses plaintext LAN auth", async () => {
    const { app, access } = await fixture();
    const { code } = await pairCode(app, "desktop");
    const lan = withPeer(app, "192.168.1.20");

    const plain = await lan.request("http://192.168.1.5:3747/api/access/pair", {
      method: "POST",
      headers: json,
      body: JSON.stringify({
        code,
        deviceName: "Remote desktop",
        kind: "desktop",
        delivery: "bearer",
      }),
    });
    assert.equal(plain.status, 403);
    assert.equal(
      ((await plain.json()) as { error: { code: string } }).error.code,
      "TLS_REQUIRED",
    );

    const redeem = await lan.request(`${SECURE}/api/access/pair`, {
      method: "POST",
      headers: json,
      body: JSON.stringify({
        code,
        deviceName: "Remote desktop",
        kind: "desktop",
        delivery: "bearer",
      }),
    });
    const grant = (await redeem.json()) as {
      device: { id: string };
      credential: string;
    };
    assert.match(grant.credential, /^nd_dev_[0-9a-f]{16}\./);
    assert.equal(redeem.headers.get("set-cookie"), null);

    const bearer = { authorization: `Bearer ${grant.credential}` };
    assert.equal(
      (await lan.request(`${SECURE}/api/ping`, { headers: bearer })).status,
      200,
    );
    // Device credentials never travel over plaintext from the LAN.
    const plainUse = await lan.request("http://192.168.1.5:3747/api/ping", {
      headers: bearer,
    });
    assert.equal(plainUse.status, 403);
    assert.equal(
      ((await plainUse.json()) as { error: { code: string } }).error.code,
      "TLS_REQUIRED",
    );
    void access;
  });

  it("throttles wrong codes with Retry-After", async () => {
    const { app } = await fixture();
    const lan = withPeer(app, "203.0.113.9");
    let last: Response | undefined;
    for (let i = 0; i < 11; i += 1) {
      last = await lan.request(`${SECURE}/api/access/pair`, {
        method: "POST",
        headers: json,
        body: JSON.stringify({
          code: `WRONG${i}XX`,
          deviceName: "x",
          kind: "browser",
        }),
      });
    }
    assert.equal(last?.status, 429);
    assert.ok(Number(last?.headers.get("retry-after")) > 0);
    assert.equal(
      ((await last!.json()) as { error: { code: string } }).error.code,
      "RATE_LIMITED",
    );
  });

  it("keeps the local token working while a stale browser is throttled", async () => {
    const { app } = await fixture();
    const peer = withPeer(app);
    const stale = { cookie: "nerve_session=nd_dev_0.stale" };
    let last = 0;
    for (let i = 0; i < 25; i += 1) {
      last = (await peer.request("/api/ping", { headers: stale })).status;
    }
    assert.equal(last, 429);
    const owner = await peer.request("/api/ping", { headers: local });
    assert.equal(owner.status, 200);
    const guess = await peer.request("/api/ping", {
      headers: { authorization: "Bearer nt_wrong" },
    });
    assert.equal(guess.status, 429);
  });

  it("restricts the local token to loopback and lets only the local owner rotate it", async () => {
    const { app, access } = await fixture();
    // Local bearer from the LAN is the deprecated remote path: accepted, flagged, never "local".
    const lan = withPeer(app, "192.168.1.20");
    const legacy = await lan.request(`${SECURE}/api/ping`, { headers: local });
    assert.equal(legacy.status, 200);
    assert.equal(access.legacyBearerSeen, true);
    const rotateRemote = await lan.request(
      `${SECURE}/api/access/local-token/rotate`,
      { method: "POST", headers: local },
    );
    assert.equal(rotateRemote.status, 403);
    // The cookie form is loopback-only.
    const cookie = await lan.request(`${SECURE}/api/ping`, {
      headers: { cookie: `nerve_token=${TOKEN}` },
    });
    assert.equal(cookie.status, 401);
    // Behind a forwarding proxy the local credential is refused outright.
    const proxied = await withPeer(app).request(
      "/api/access/local-token/rotate",
      {
        method: "POST",
        headers: { ...local, "x-forwarded-for": "1.2.3.4" },
      },
    );
    assert.equal(proxied.status, 403);

    const rotate = await withPeer(app).request(
      "/api/access/local-token/rotate",
      { method: "POST", headers: local },
    );
    assert.equal(rotate.status, 200);
    assert.notEqual(access.localToken, TOKEN);
    assert.equal(
      (await withPeer(app).request("/api/ping", { headers: local })).status,
      401,
    );
    assert.equal(
      (
        await withPeer(app).request("/api/ping", {
          headers: { authorization: `Bearer ${access.localToken}` },
        })
      ).status,
      200,
    );
  });

  it("revokes all devices except the caller", async () => {
    const { app } = await fixture();
    const peer = withPeer(app, "192.168.1.20");
    const creds: string[] = [];
    for (const name of ["a", "b", "c"]) {
      const { code } = await pairCode(app);
      const r = await peer.request(`${SECURE}/api/access/pair`, {
        method: "POST",
        headers: json,
        body: JSON.stringify({
          code,
          deviceName: name,
          kind: "browser",
          delivery: "bearer",
        }),
      });
      creds.push(((await r.json()) as { credential: string }).credential);
    }
    const auth = (i: number) => ({ authorization: `Bearer ${creds[i]}` });
    const result = await peer.request(
      `${SECURE}/api/access/devices/revoke-all`,
      { method: "POST", headers: { ...auth(0), ...json }, body: "{}" },
    );
    assert.deepEqual(await result.json(), { revoked: 2 });
    assert.equal(
      (await peer.request(`${SECURE}/api/ping`, { headers: auth(0) })).status,
      200,
    );
    assert.equal(
      (await peer.request(`${SECURE}/api/ping`, { headers: auth(1) })).status,
      401,
    );
  });

  it("requires the Origin proof for cookie-authenticated writes and WebSockets-style requests", async () => {
    const { app } = await fixture();
    const peer = withPeer(app, "192.168.1.20");
    const { code } = await pairCode(app);
    const redeem = await peer.request(`${SECURE}/api/access/pair`, {
      method: "POST",
      headers: json,
      body: JSON.stringify({ code, deviceName: "b", kind: "browser" }),
    });
    const cookie = (redeem.headers.get("set-cookie") ?? "").split(";")[0]!;
    const noOrigin = await peer.request(`${SECURE}/api/access/pairing-codes`, {
      method: "POST",
      headers: { cookie, ...json },
      body: JSON.stringify({ purpose: "mobile" }),
    });
    assert.equal(noOrigin.status, 403);
    const sameOrigin = await peer.request(
      `${SECURE}/api/access/pairing-codes`,
      {
        method: "POST",
        headers: { cookie, ...json, origin: "https://192.168.1.5:3748" },
        body: JSON.stringify({ purpose: "mobile" }),
      },
    );
    assert.equal(sameOrigin.status, 200);
  });

  it("lets a web client on another origin in with its own credential only", async () => {
    const { app, access } = await fixture();
    const web = new Hono();
    web.use("*", webClientCors);
    web.route("/", app);
    const peer = withPeer(web);
    const page = {
      origin: "http://127.0.0.1:3750",
      "sec-fetch-site": "same-site",
    };
    const { code } = await pairCode(app, "browser");
    const redeem = await peer.request("/api/access/pair", {
      method: "POST",
      headers: { ...json, ...page },
      body: JSON.stringify({
        code,
        deviceName: "b",
        kind: "browser",
        delivery: "bearer",
      }),
    });
    assert.equal(
      redeem.headers.get("access-control-allow-origin"),
      "http://127.0.0.1:3750",
    );
    assert.equal(redeem.headers.get("access-control-allow-credentials"), null);
    const { credential, device } = (await redeem.json()) as {
      credential: string;
      device: { id: string };
    };
    const ping = async (headers: Record<string, string>) =>
      (await peer.request("/api/ping", { headers })).status;
    assert.equal(
      await ping({ ...page, authorization: `Bearer ${credential}` }),
      200,
    );
    // The browser attaches these to any page on this machine.
    assert.equal(
      await ping({ ...page, cookie: `nerve_session=${credential}` }),
      401,
    );
    assert.equal(await ping({ ...page, cookie: `nerve_token=${TOKEN}` }), 401);
    assert.equal(await ping({ ...page, ...local }), 403);
    const elsewhere = { origin: "https://evil.example" };
    assert.equal(
      await ping({ ...elsewhere, authorization: `Bearer ${credential}` }),
      403,
    );

    // WebSockets: one ticket opens one socket, and only while still paired.
    const ticket = async () => {
      const reply = await peer.request("/api/access/socket-tickets", {
        method: "POST",
        headers: { ...page, authorization: `Bearer ${credential}` },
      });
      return ((await reply.json()) as { ticket: string }).ticket;
    };
    const open = async (value: string, headers: Record<string, string>) => {
      const outcome = await access.gate.authenticate(
        {
          method: "GET",
          url: new URL(`http://127.0.0.1/ws/conversations?ticket=${value}`),
          headers: new Headers({ host: "127.0.0.1", ...headers }),
          peerAddress: "127.0.0.1",
          secureTransport: false,
        },
        { websocket: true },
      );
      return outcome.ok;
    };
    const first = await ticket();
    assert.equal(await open(first, page), true);
    assert.equal(await open(first, page), false);
    assert.equal(await open(await ticket(), elsewhere), false);
    const late = await ticket();
    await access.store.revoke(device.id);
    assert.equal(await open(late, page), false);
  });

  it("reports session state without a credential", async () => {
    const { app } = await fixture();
    const lan = withPeer(app, "192.168.1.20");
    const anonymous = await lan.request(
      "http://192.168.1.5:3747/api/access/session",
    );
    assert.equal(anonymous.status, 200);
    const session = (await anonymous.json()) as {
      authenticated: boolean;
      principal: string;
      pairingAvailable: boolean;
      pairingBlockedReason?: string;
    };
    assert.equal(session.authenticated, false);
    assert.equal(session.principal, "none");
    assert.equal(session.pairingAvailable, false);
    assert.equal(session.pairingBlockedReason, "plaintext_transport");
    const own = await withPeer(app).request("/api/access/session", {
      headers: local,
    });
    assert.equal(
      ((await own.json()) as { principal: string }).principal,
      "local",
    );
  });
});

describe("publicUrl behind a trusted proxy", () => {
  const settings = {
    publicUrl: "https://nerve.example.com",
    trustProxyPeers: ["172.17.0.0/16"],
  };
  const origin = "https://nerve.example.com";
  const proxied = (extra: Record<string, string> = {}) => ({
    host: "nerve.example.com",
    "x-forwarded-for": "203.0.113.7",
    "x-forwarded-proto": "https",
    ...extra,
  });

  it("refuses a remote request without a credential", async () => {
    const { app } = await fixture(settings);
    const proxy = withPeer(app, "172.17.0.2");
    const response = await proxy.request(`${origin}/api/ping`, {
      headers: proxied(),
    });
    assert.equal(response.status, 401);
    const mint = await proxy.request(`${origin}/api/access/pairing-codes`, {
      method: "POST",
      headers: proxied(json),
      body: JSON.stringify({ purpose: "browser" }),
    });
    assert.equal(mint.status, 401);
  });

  it("lets a remote browser pair with an ordinary code", async () => {
    const { app, access } = await fixture(settings);
    const code = await access.createPairingCode("browser", 120);
    assert.deepEqual(code.links, [
      {
        kind: "public",
        label: "Public URL",
        url: `${origin}/#pair=${code.code}`,
      },
    ]);
    const proxy = withPeer(app, "172.17.0.2");
    const redeem = await proxy.request(`${origin}/api/access/pair`, {
      method: "POST",
      headers: proxied(json),
      body: JSON.stringify({
        code: code.code,
        deviceName: "Laptop",
        kind: "browser",
      }),
    });
    assert.equal(redeem.status, 200);
    const cookie = (redeem.headers.get("set-cookie") ?? "").split(";")[0]!;
    const ping = await proxy.request(`${origin}/api/ping`, {
      headers: proxied({ cookie }),
    });
    assert.equal(ping.status, 200);
  });

  it("prints a browser pairing code on first start until a device exists", async (t) => {
    const { access } = await fixture(settings);
    t.mock.method(process.stdout, "write", () => true);
    const code = await access.announceFirstRun({ remote: true });
    assert.equal(code?.purpose, "browser");
    assert.equal(code?.links[0]?.kind, "public");
    await access.store.create({
      name: "d",
      kind: "browser",
      method: "pairing",
    });
    assert.equal(await access.announceFirstRun({ remote: true }), undefined);
  });
});

describe("devices.json written by a release with passkeys", () => {
  it("loads and keeps a passkey device signed in", async () => {
    const { app, paths } = await fixture();
    const secret = "s".repeat(43);
    const id = "dev_0123456789abcdef";
    const now = Date.now();
    await mkdir(dirname(paths.devicesPath), { recursive: true });
    await writeFile(
      paths.devicesPath,
      JSON.stringify({
        version: 1,
        devices: [
          {
            device: {
              id,
              name: "Old browser",
              kind: "browser",
              createdAt: now,
              lastSeenAt: now,
              method: "passkey",
              expiresAt: now + DEVICE_ABSOLUTE_LIFETIME_MS,
            },
            secretHash: createHash("sha256").update(secret).digest("hex"),
            secretIssuedAt: now,
          },
        ],
        owner: {
          passkeys: [
            {
              id: "pk1",
              publicKey: "k",
              counter: 0,
              name: "Key",
              createdAt: now,
            },
          ],
        },
      }),
    );
    const response = await withPeer(app, "192.168.1.20").request(
      `${SECURE}/api/access/devices`,
      { headers: { authorization: `Bearer nd_${id}.${secret}` } },
    );
    assert.equal(response.status, 200);
    const { devices } = (await response.json()) as {
      devices: Array<{ method: string; current: boolean }>;
    };
    assert.deepEqual(
      devices.map((d) => [d.method, d.current]),
      [["passkey", true]],
    );
  });
});

describe("web push routes", () => {
  it("serves push only to paired devices", async () => {
    const { app } = await fixture();
    const peer = withPeer(app);
    for (const [method, path] of [
      ["GET", "/api/access/push"],
      ["DELETE", "/api/access/push/subscription"],
      ["POST", "/api/access/push/test"],
    ] as const) {
      const response = await peer.request(path, { method, headers: local });
      assert.equal(response.status, 403, `${method} ${path}`);
    }
  });
});

describe("private tunnel requests", () => {
  const HOST = "pc.tail1234.ts.net";

  /** A request on a socket the tunnel listener accepted (loopback peer). */
  function fromTunnel<T extends Hono>(app: T): T {
    const server = new EventEmitter();
    markTunnelListener(server as unknown as Server);
    const socket = { remoteAddress: "127.0.0.1" } as Socket;
    server.emit("connection", socket);
    const original = app.request.bind(app);
    app.request = ((input: RequestInfo | URL, init?: RequestInit) =>
      original(input, init, { incoming: { socket } })) as T["request"];
    return app;
  }

  it("refuses the legacy daemon-token bearer, however it is presented", async () => {
    const { app, access } = await fixture();
    access.tunnelOrigin = new URL(`https://${HOST}`);
    const response = await fromTunnel(app).request(`https://${HOST}/api/ping`, {
      headers: { ...local, "x-forwarded-for": "100.64.0.9" },
    });
    assert.equal(response.status, 401);
    assert.equal(access.legacyBearerSeen, false);
  });

  it("refuses requests marked as Funnel traffic", async () => {
    const { app, access } = await fixture();
    access.tunnelOrigin = new URL(`https://${HOST}`);
    const response = await fromTunnel(app).request(`https://${HOST}/api/ping`, {
      headers: { "tailscale-funnel-request": "?1" },
    });
    assert.equal(response.status, 403);
  });

  it("lists the tunnel pairing link first, and only while it is on", async () => {
    const { access } = await fixture();
    assert.equal(
      (await access.createPairingCode("mobile", 120)).links.some(
        (link) => link.kind === "tunnel",
      ),
      false,
    );
    access.tunnelOrigin = new URL(`https://${HOST}:8443`);
    const links = (await access.createPairingCode("mobile", 120)).links;
    assert.equal(links[0]?.kind, "tunnel");
    assert.ok(
      links[0]?.url.startsWith(`https://${HOST}:8443/#pair=`),
      links[0]?.url,
    );
  });
});
