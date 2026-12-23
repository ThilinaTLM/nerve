// Serves the built GPUI web client and passes `/api` and `/ws` on to a dev
// slot's daemon with its token, as the Svelte dev server does.
// `node serve-web.ts <nerve home> <directory> <port>`; started by web-gpui.ts.
import { readFile } from "node:fs/promises";
import http from "node:http";
import net from "node:net";
import { extname, join, normalize } from "node:path";

const [home, directory, portText] = process.argv.slice(2);
if (!home || !directory || !portText) {
  throw new Error("Usage: serve-web.ts <nerve home> <directory> <port>");
}
const port = Number(portText);
const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};

/** Read per request: the daemon rotates its token and may restart. */
async function daemon(): Promise<{ port: number; token: string }> {
  const [record, token] = await Promise.all([
    readFile(join(home, "daemon.json"), "utf8"),
    readFile(join(home, "secrets", "daemon-token"), "utf8"),
  ]);
  return { port: JSON.parse(record).port, token: token.trim() };
}

/** The proxy adds the daemon's token, so it answers only its own page:
 * another site's requests carry a foreign Origin, or Host after rebinding. */
function trusted(request: http.IncomingMessage): boolean {
  const hosts = [`127.0.0.1:${port}`, `localhost:${port}`];
  const { host, origin } = request.headers;
  return (
    host !== undefined &&
    hosts.includes(host) &&
    (origin === undefined || origin === `http://${host}`) &&
    !["cross-site", "same-site"].includes(
      String(request.headers["sec-fetch-site"]),
    )
  );
}

function forwarded(
  request: http.IncomingMessage,
  target: { port: number; token: string },
): http.IncomingHttpHeaders {
  const headers: http.IncomingHttpHeaders = {
    ...request.headers,
    host: `127.0.0.1:${target.port}`,
    authorization: `Bearer ${target.token}`,
  };
  delete headers.origin;
  delete headers.referer;
  delete headers.cookie;
  for (const name of Object.keys(headers)) {
    if (name.startsWith("sec-fetch-")) delete headers[name];
  }
  return headers;
}

async function proxy(
  request: http.IncomingMessage,
  response: http.ServerResponse,
): Promise<void> {
  const target = await daemon();
  const upstream = http.request(
    {
      host: "127.0.0.1",
      port: target.port,
      path: request.url,
      method: request.method,
      headers: forwarded(request, target),
    },
    (reply) => {
      response.writeHead(reply.statusCode ?? 502, reply.headers);
      reply.pipe(response);
    },
  );
  upstream.on("error", () => {
    if (!response.headersSent) response.writeHead(502);
    response.end();
  });
  request.pipe(upstream);
}

async function serveFile(
  request: http.IncomingMessage,
  response: http.ServerResponse,
): Promise<void> {
  const { pathname } = new URL(request.url ?? "/", "http://localhost");
  const name = normalize(pathname === "/" ? "/index.html" : pathname);
  const type = TYPES[extname(name)];
  if (!type) throw new Error("not found");
  const body = await readFile(join(directory, name));
  response.writeHead(200, {
    "content-type": type,
    "cache-control": "no-cache",
  });
  response.end(body);
}

const server = http.createServer((request, response) => {
  if (!trusted(request)) {
    // A link from another page may open the app, but not reach the daemon.
    if (request.url?.startsWith("/api") || request.method !== "GET") {
      response.writeHead(403).end();
      return;
    }
  }
  const toDaemon = request.url?.startsWith("/api");
  (toDaemon ? proxy : serveFile)(request, response).catch(() => {
    if (!response.headersSent) response.writeHead(toDaemon ? 502 : 404);
    response.end();
  });
});

server.on("upgrade", (request, client: net.Socket, head: Buffer) => {
  if (!trusted(request) || !request.url?.startsWith("/ws/")) {
    client.end("HTTP/1.1 403 Forbidden\r\n\r\n");
    return;
  }
  daemon()
    .then((target) => {
      const upstream = net.connect(target.port, "127.0.0.1", () => {
        const headers = Object.entries(forwarded(request, target))
          .map(([name, value]) => `${name}: ${value}\r\n`)
          .join("");
        upstream.write(`GET ${request.url} HTTP/1.1\r\n${headers}\r\n`);
        upstream.write(head);
        upstream.pipe(client).pipe(upstream);
      });
      upstream.on("close", () => client.destroy());
      upstream.on("error", () => client.destroy());
      client.on("close", () => upstream.destroy());
      client.on("error", () => upstream.destroy());
    })
    .catch(() => client.end("HTTP/1.1 502 Bad Gateway\r\n\r\n"));
});

server.listen(port, "127.0.0.1", () => {
  console.log(`[nerve] GPUI web client: http://127.0.0.1:${port}`);
});
