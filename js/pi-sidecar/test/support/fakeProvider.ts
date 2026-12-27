/* eslint-disable @typescript-eslint/no-explicit-any -- the frames and provider bodies are untyped JSON */
import { once } from "node:events";
import { createServer, type IncomingMessage } from "node:http";
import type { AddressInfo } from "node:net";
import { after } from "node:test";

export type Recorded = {
  path: string;
  headers: IncomingMessage["headers"];
  body: Buffer;
  json: any;
};

/** `data:` lines of an OpenAI Chat Completions stream. */
function completion(deltas: object[], finish: string): string {
  const chunk = (delta: object, reason: string | null = null) =>
    `data: ${JSON.stringify({
      id: "c1",
      object: "chat.completion.chunk",
      created: 1,
      model: "fake",
      choices: [{ index: 0, delta, finish_reason: reason }],
    })}\n\n`;
  return [
    ...deltas.map((delta) => chunk(delta)),
    chunk({}, finish),
    "data: [DONE]\n\n",
  ].join("");
}

function anthropic(events: [string, object][]): string {
  return events
    .map(
      ([type, data]) =>
        `event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`,
    )
    .join("");
}

const ANTHROPIC_TOOL_CALL = anthropic([
  [
    "message_start",
    {
      message: {
        id: "msg_1",
        type: "message",
        role: "assistant",
        model: "fake",
        content: [],
        usage: { input_tokens: 3, output_tokens: 1 },
      },
    },
  ],
  [
    "content_block_start",
    {
      index: 0,
      content_block: {
        type: "tool_use",
        id: "toolu_1",
        name: "read",
        input: {},
      },
    },
  ],
  [
    "content_block_delta",
    {
      index: 0,
      delta: { type: "input_json_delta", partial_json: '{"path":"a"}' },
    },
  ],
  ["content_block_stop", { index: 0 }],
  [
    "message_delta",
    { delta: { stop_reason: "tool_use" }, usage: { output_tokens: 5 } },
  ],
  ["message_stop", {}],
]);

/**
 * A fake model, token and transcription server. A completion request picks its
 * answer by model id.
 */
export async function startFakeProvider() {
  const requests: Recorded[] = [];
  const tokens = { count: 0, fail: false };
  const server = createServer(async (request, response) => {
    const chunks: Buffer[] = [];
    for await (const chunk of request) chunks.push(chunk as Buffer);
    const body = Buffer.concat(chunks);
    let json: any;
    try {
      json = JSON.parse(body.toString());
    } catch {
      json = undefined;
    }
    const path = request.url ?? "";
    requests.push({ path, headers: request.headers, body, json });
    const sse = (text: string) => {
      response.writeHead(200, { "content-type": "text/event-stream" });
      response.end(text);
    };
    const reply = (status: number, value: object) => {
      response.writeHead(status, { "content-type": "application/json" });
      response.end(JSON.stringify(value));
    };
    if (path.startsWith("/oauth/token")) {
      tokens.count++;
      if (tokens.fail) return reply(500, { error: "down" });
      return reply(200, {
        access_token: `access-${tokens.count}`,
        refresh_token: `refresh-${tokens.count}`,
        expires_in: 3600,
      });
    }
    if (path.startsWith("/transcribe")) {
      if (path.endsWith("hang")) return;
      if (path.endsWith("limit")) return reply(429, { detail: "slow down" });
      return reply(200, { text: "hello" });
    }
    if (path.includes("/messages")) return sse(ANTHROPIC_TOOL_CALL);
    switch (json?.model) {
      case "busy":
        return reply(429, { error: { message: "Too many requests" } });
      case "full":
        return reply(400, {
          error: {
            message:
              "This model's maximum context length is 8000 tokens. Please reduce the length of the messages.",
          },
        });
      case "hang":
        response.writeHead(200, { "content-type": "text/event-stream" });
        response.write(
          completion([{ content: "wait" }], "stop").split("\n\n")[0] + "\n\n",
        );
        return;
      default:
        // The emoji arrives as two halves of a surrogate pair.
        return sse(
          completion(
            [
              { role: "assistant", content: "Hi \ud83d" },
              { content: "\ude00!" },
              {
                tool_calls: [
                  {
                    index: 0,
                    id: "call_1",
                    type: "function",
                    function: { name: "read", arguments: '{"pa' },
                  },
                ],
              },
              {
                tool_calls: [{ index: 0, function: { arguments: 'th":"a"}' } }],
              },
            ],
            "tool_calls",
          ),
        );
    }
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  after(() => {
    server.closeAllConnections();
    server.close();
  });
  return { url, requests, tokens };
}

export function customModel(
  url: string,
  id: string,
  overrides: Record<string, unknown> = {},
) {
  return {
    id,
    name: id,
    provider: "local",
    api: "openai-completions",
    baseUrl: `${url}/v1`,
    reasoning: false,
    input: ["text", "image"],
    cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
    contextWindow: 8000,
    maxTokens: 1000,
    ...overrides,
  };
}
