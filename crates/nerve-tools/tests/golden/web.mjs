// pnpm exec tsx crates/nerve-tools/tests/golden/web.mjs
// What `web_fetch` of the TypeScript code answers against a local server. `$ORIGIN`,
// `$DIR` and `$HASH` stand for what differs between runs.
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const { executeWebFetch } = await import(
  join(here, "../../../../packages/tools/src/execution/web/web-fetch.ts")
);

const lines = (prefix, n) =>
  Array.from({ length: n }, (_, i) => `${prefix} ${i + 1}`).join("\n");
const type = (value) => ({ "content-type": value });
/** `path: [status, headers, body]`. */
const routes = {
  "/text": [200, type("text/plain; charset=utf-8"), "hello\nworld"],
  "/long": [200, type("text/plain"), lines("row é", 500)],
  "/json": [200, type("application/json"), '{"b":1,"a":[1.50,true]}'],
  "/bigjson": [
    200,
    type("Application/JSON"),
    JSON.stringify({ rows: Array.from({ length: 80 }, (_, i) => i) }),
  ],
  "/page": [200, type("text/html"), "<h1>T</h1><p>a <b>b</b></p>"],
  "/longpage": [200, type("text/html; charset=utf-8"), lines("<p>p</p>", 200)],
  "/badjson": [200, type("application/json"), "{nope"],
  "/binary": [200, type("image/png"), "not really"],
  "/untyped": [404, {}, "gone"],
  "/empty": [204, type("text/plain"), ""],
  "/redirect": [302, { location: "/text" }, "moved"],
  "/loop": [301, { location: "/loop" }, ""],
  "/nowhere": [302, type("text/plain"), "no location"],
  "/huge": [200, type("text/plain"), "x".repeat(8 * 1024 * 1024 + 1)],
};
const server = createServer((request, response) => {
  const [status, headers, body] = routes[request.url.split("?")[0]];
  response.writeHead(status, headers).end(body);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const origin = `http://127.0.0.1:${server.address().port}`;
const directory = mkdtempSync(join(tmpdir(), "nerve-web-golden-"));

const cases = [
  ...Object.keys(routes).map((path) => ({ args: { url: `$ORIGIN${path}` } })),
  { args: { url: "$ORIGIN/json", raw: true } },
  { args: { url: "$ORIGIN/text?token=secret&a=1" } },
  { args: { url: "  " } },
  { args: { url: "not a url" } },
  { args: { url: "ftp://example.com/x" } },
  { args: { url: "http://user:pw@example.com/" } },
  { args: { url: "$ORIGIN/text" }, guarded: true },
  { args: { url: "http://printer.localhost./" }, guarded: true },
  { args: { url: "http://[::1]:1/" }, guarded: true },
  { args: { url: "$ORIGIN/text" }, refused: true },
];
const normalize = (value) =>
  JSON.parse(
    JSON.stringify(value)
      .replaceAll(origin, "$ORIGIN")
      .replaceAll(directory, "$DIR")
      .replace(/\$DIR\/[0-9a-f]{12}/g, "$DIR/$HASH"),
  );

const results = [];
for (const input of cases) {
  const url = input.refused
    ? "http://127.0.0.1:1/"
    : input.args.url.replace("$ORIGIN", origin);
  let outcome;
  try {
    const result = await executeWebFetch(
      { ...input.args, url },
      {
        artifactDir: directory,
        webFetchPolicy: { allowPrivateNetwork: !input.guarded },
      },
    );
    outcome = { result };
  } catch (error) {
    outcome = {
      error: {
        code: error.code ?? null,
        message: error.message,
        details: error.details ?? null,
      },
    };
  }
  results.push({ ...input, ...normalize(outcome) });
}
server.close();
rmSync(directory, { recursive: true, force: true });
delete routes["/huge"];
writeFileSync(
  join(here, "web.json"),
  `${JSON.stringify({ routes, cases: results })}\n`,
);
console.log(results.length);
