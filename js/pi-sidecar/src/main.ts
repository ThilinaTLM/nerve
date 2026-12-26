/**
 * The model runtime: pi-ai behind the stdio protocol of protocol/schema.json.
 * Stdout carries frames only; everything else goes to stderr.
 */
import { Writable } from "node:stream";
import { format } from "node:util";
import { Peer } from "./rpc.js";
import { createHandlers } from "./server.js";

declare const __SIDECAR_VERSION__: string;
declare const __PI_VERSION__: string;

const writeStdout = process.stdout.write.bind(process.stdout);
const output = new Writable({
  write: (chunk, _encoding, callback) => {
    writeStdout(chunk, callback);
  },
});
process.stdout.write = process.stderr.write.bind(process.stderr);
for (const method of ["log", "info", "debug", "warn", "error"] as const) {
  console[method] = (...args: unknown[]) => {
    process.stderr.write(`${format(...args)}\n`);
  };
}

function fatal(error: unknown): void {
  process.stderr.write(`${format(error)}\n`);
  process.exit(1);
}
process.on("uncaughtException", fatal);
process.on("unhandledRejection", fatal);
// The server is gone: there is nobody to answer.
process.stdout.on("error", () => process.exit(1));

const { handlers, shutdown } = createHandlers({
  peer: () => peer,
  version: __SIDECAR_VERSION__,
  piVersion: __PI_VERSION__,
  exit: () => process.exit(0),
});
const peer: Peer = new Peer(
  process.stdin,
  output,
  handlers,
  () => {
    // Stdin closed. A lease can no longer be served, so do not wait long.
    setTimeout(() => process.exit(0), 2_000);
    void shutdown().then(() => process.exit(0));
  },
  fatal,
);
peer.start();
