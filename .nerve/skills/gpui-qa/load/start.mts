// Starts a load for performance measurements: a new conversation on a dev slot
// that runs one of the prompts beside this file. Usage: see ../performance.md.
import { randomUUID } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { conversationChannelOperations } from "../../../../packages/contracts/src/domains/core/channel.ts";
import { STREAM_SUBSCRIPTION_CAPABILITY } from "../../../../packages/contracts/src/wire/index.ts";
import { createMessageFactory } from "../../../../packages/protocol/src/messages/message-factory.ts";
import { ProtocolClientConnection } from "../../../../packages/protocol/src/connections/client-connection.ts";
import { ProtocolClientSession } from "../../../../packages/protocol/src/sessions/client-session.ts";
import { nodeWebSocketTransportFactory } from "../../../../packages/protocol/src/adapters/websocket-transport.ts";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../../../..");
const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: { slot: { type: "string" }, project: { type: "string" } },
});
const [load = ""] = positionals;
const prompt = join(here, `${basename(load)}.md`);
if (!load || !existsSync(prompt) || !values.slot || !values.project) {
  console.error(
    "usage: start.mts sub-agents|long-answer --slot N --project DIR",
  );
  process.exit(2);
}
const project = resolve(values.project);
if (load === "sub-agents" && existsSync(join(project, "perf-load"))) {
  console.error(
    `${project}/perf-load is left from an earlier run; remove it first.`,
  );
  process.exit(2);
}

const home = join(root, `data/storage-${values.slot}`);
if (!existsSync(join(home, "daemon.json"))) {
  console.error(
    `Slot ${values.slot} has no daemon; start it with: pnpm dev --slot ${values.slot}`,
  );
  process.exit(2);
}
const { port } = JSON.parse(readFileSync(join(home, "daemon.json"), "utf8"));
const token = readFileSync(join(home, "secrets/daemon-token"), "utf8").trim();

const createMessage = createMessageFactory({
  source: {
    role: "ui",
    id: "perf-load",
    instanceId: `perf-${Date.now()}`,
    name: "perf load",
  },
  target: { role: "workbench_server" },
});
const ready = Promise.withResolvers<void>();
const connection = new ProtocolClientConnection({
  transport: nodeWebSocketTransportFactory(
    () =>
      new WebSocket(`ws://127.0.0.1:${port}/ws/conversations`, {
        headers: { authorization: `Bearer ${token}` },
      }),
  ),
  createSession: ({ send, onDisconnect }) =>
    new ProtocolClientSession({
      createMessage,
      capabilities: [
        "encoding.json",
        "event.notify",
        STREAM_SUBSCRIPTION_CAPABILITY,
        ...conversationChannelOperations.flatMap(
          (o) => o.requiredCapability ?? [],
        ),
      ],
      requiredCapabilities: ["encoding.json", "event.notify"],
      send,
      onDisconnect,
      onReady: () => ready.resolve(),
    }),
  onError: (error: unknown) => ready.reject(error),
});
await connection.start();
await ready.promise;
const request = (method: string, params: object): Promise<unknown> =>
  connection.request(method as never, params as never, { timeoutMs: 30_000 });

const projects = (await request("project.list", {})) as {
  id: string;
  directory: string;
}[];
const target = projects.find((p) => p.directory === project);
if (!target) {
  console.error(
    `${project} is not a project on slot ${values.slot}; open it there first.`,
  );
  process.exit(2);
}
const id = `conv_${randomUUID().replaceAll("-", "")}`;
await request("conversation.create", {
  id,
  projectId: target.id,
  title: `Perf load: ${load}`,
  config: { workingDirectory: project },
  overrides: {},
});
await request("input.submit", {
  conversationId: id,
  inputId: `input_${randomUUID().replaceAll("-", "")}`,
  text: readFileSync(prompt, "utf8"),
  source: "user",
});
console.log(`${id} started ${new Date().toISOString()}`);
process.exit(0);
