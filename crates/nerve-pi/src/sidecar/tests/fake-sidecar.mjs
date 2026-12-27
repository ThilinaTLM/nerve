// A sidecar that misbehaves on demand; FAKE_MODE picks how.
const mode = process.env.FAKE_MODE ?? "";
const send = (frame) => {
  const json = Buffer.from(JSON.stringify(frame));
  const header = Buffer.alloc(8);
  header.writeUInt32BE(json.length, 0);
  process.stdout.write(Buffer.concat([header, json]));
};
const ok = (id, value) => send({ k: "res", id, ok: value });

let buffer = Buffer.alloc(0);
let hanging;
process.stdin.on("end", () => process.exit(0));
process.stdin.on("data", (chunk) => {
  buffer = Buffer.concat([buffer, chunk]);
  while (buffer.length >= 8) {
    const json = buffer.readUInt32BE(0);
    const length = 8 + json + buffer.readUInt32BE(4);
    if (buffer.length < length) return;
    const frame = JSON.parse(buffer.subarray(8, 8 + json));
    buffer = buffer.subarray(length);
    handle(frame);
  }
});

function handle({ k, id, m, p }) {
  if (k === "cancel") {
    if (id === hanging) ok(hanging, "cancelled");
    send({ k: "req", id: 1, m: "seen.cancel", p: { id } });
    return;
  }
  if (k !== "req") return;
  if (m === "hello")
    return ok(id, {
      protocol: 1,
      version: mode === "old" ? "0.0.1" : p.version,
      piVersion: "x",
      warming: { maxAgeMs: 1, maxIdleAgeMs: 1 },
    });
  if (m === "ping") return mode === "deaf" ? undefined : ok(id, {});
  if (m === "shutdown") {
    ok(id, {});
    return process.stdout.write("", () => process.exit(0));
  }
  if (m === "crash") process.exit(3);
  if (m === "hang") return (hanging = id);
  if (m === "flood") {
    for (let index = 0; index < 500; index += 1)
      send({
        k: "ev",
        id,
        e: { type: "text_delta", contentIndex: 0, delta: "x" },
      });
    return ok(id, {});
  }
  if (m === "pid") return ok(id, process.pid);
  // The request auth a sign-in gives, chosen by the model id.
  if (m === "auth.resolve") {
    const answers = {
      enterprise: {
        baseUrl: "https://api.enterprise.githubcopilot.com",
        apiKey: "test-key",
        headers: { "X-Test-Auth": "test-header" },
      },
      key: { apiKey: "test-key" },
      empty: { baseUrl: "" },
    };
    return ok(id, answers[p.model.id] ?? null);
  }
  // A short answer; the host is told what was asked.
  if (m === "stream") {
    send({ k: "req", id: 1, m: "seen.stream", p });
    for (const [type, delta] of [
      ["thinking_delta", "hm"],
      ["text_delta", "ok"],
    ])
      send({ k: "ev", id, e: { type, contentIndex: 0, delta } });
    return ok(id, {
      message: {
        stopReason: "stop",
        content: [{ type: "text", text: " ok " }],
      },
      classification: { retryable: false, contextOverflow: false },
    });
  }
  ok(id, {});
}
